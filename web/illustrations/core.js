(() => {
  "use strict";
  const MIB = 1024 ** 2;
  const MODES = ["original", "warm", "cool", "gray16", "dark"];
  const MAX_PIXELS = 24_000_000;

  function checkSettings(input) {
    const result = {};
    for (const [key, min, max] of [
      ["x", 0, 99], ["y", 0, 99], ["width", 1, 100], ["height", 1, 100], ["maxEdge", 32, 4096],
    ]) {
      const value = input[key];
      if (!Number.isInteger(value) || value < min || value > max) throw Error(key + " 超出范围");
      result[key] = value;
    }
    if (result.x + result.width > 100 || result.y + result.height > 100) {
      throw Error("裁剪区域不能超出原图");
    }
    if (!MODES.includes(input.mode)) throw Error("未知色调");
    return Object.freeze({ ...result, mode: input.mode });
  }

  function plan(w, h, settings) {
    if (!Number.isSafeInteger(w) || !Number.isSafeInteger(h) || w < 1 || h < 1 || w * h > MAX_PIXELS) {
      throw Error("原图像素过多或尺寸无效（最多 2400 万像素）");
    }
    const s = checkSettings(settings);
    const sx = Math.floor(w * s.x / 100);
    const sy = Math.floor(h * s.y / 100);
    const sw = Math.ceil(w * (s.x + s.width) / 100) - sx;
    const sh = Math.ceil(h * (s.y + s.height) / 100) - sy;
    const scale = Math.min(1, s.maxEdge / Math.max(sw, sh));
    const width = Math.max(1, Math.round(sw * scale));
    const height = Math.max(1, Math.round(sh * scale));
    return { sx, sy, sw, sh, width, height };
  }

  function tone(pixels, mode) {
    if (!MODES.includes(mode)) throw Error("未知色调");
    if (mode === "original") return;
    for (let i = 0; i < pixels.length; i += 4) {
      if (mode === "gray16") {
        const y = 0.2126 * pixels[i] + 0.7152 * pixels[i + 1] + 0.0722 * pixels[i + 2];
        pixels[i] = pixels[i + 1] = pixels[i + 2] = Math.round(y / 17) * 17;
      } else if (mode === "dark") {
        pixels[i] = 255 - pixels[i];
        pixels[i + 1] = 255 - pixels[i + 1];
        pixels[i + 2] = 255 - pixels[i + 2];
      } else {
        const warm = mode === "warm";
        pixels[i] = pixels[i] * (warm ? 1.08 : 0.93);
        pixels[i + 1] = pixels[i + 1] * 1.01;
        pixels[i + 2] = pixels[i + 2] * (warm ? 0.91 : 1.08);
      }
    }
  }

  async function imageKind(blob) {
    if (!blob.size || blob.size > 20 * MIB) throw Error("图片为空或超过 20 MiB");
    const b = new Uint8Array(await blob.slice(0, 16).arrayBuffer());
    const at = (offset, text) => [...text].every((c, i) => b[offset + i] === c.charCodeAt(0));
    if ([137,80,78,71,13,10,26,10].every((value, i) => b[i] === value)) return "image/png";
    if (b[0] === 255 && b[1] === 216 && b[2] === 255) return "image/jpeg";
    if (at(0, "RIFF") && at(8, "WEBP")) return "image/webp";
    throw Error("文件不是受支持的 PNG、JPEG 或 WebP");
  }

  async function processBlob(source, options) {
    const settings = checkSettings(options);
    const kind = await imageKind(source);
    // Decode a validated raster blob (not arbitrary SVG or external URLs).
    const image = await createImageBitmap(source.slice(0, source.size, kind));
    let canvas;
    try {
      const p = plan(image.width, image.height, settings);
      canvas = document.createElement("canvas");
      canvas.width = p.width;
      canvas.height = p.height;
      const ctx = canvas.getContext("2d", { willReadFrequently: settings.mode !== "original" });
      if (!ctx) throw Error("无法使用浏览器画布");
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(image, p.sx, p.sy, p.sw, p.sh, 0, 0, p.width, p.height);
      if (settings.mode !== "original") {
        const data = ctx.getImageData(0, 0, p.width, p.height);
        tone(data.data, settings.mode);
        ctx.putImageData(data, 0, 0);
      }
      const blob = await new Promise((resolve, reject) => canvas.toBlob(
        png => png ? resolve(png) : reject(Error("PNG 编码失败")), "image/png"
      ));
      return { blob, width: p.width, height: p.height };
    } finally {
      image.close();
      if (canvas) canvas.width = canvas.height = 1;
    }
  }

  globalThis.IllustrationCore = Object.freeze({ MIB, checkSettings, plan, tone, imageKind, processBlob });
})();
