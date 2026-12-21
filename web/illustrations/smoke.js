(async () => {
  const result = document.getElementById("result");
  try {
    const source = document.createElement("canvas");
    source.width = 100; source.height = 50;
    const ctx = source.getContext("2d");
    ctx.fillStyle = "rgb(102,102,102)";
    ctx.fillRect(0, 0, 50, 50);
    ctx.fillStyle = "rgba(170,170,170,.5)";
    ctx.fillRect(50, 0, 50, 50);
    const png = await new Promise(resolve => source.toBlob(resolve));
    const converted = await IllustrationCore.processBlob(png,
      { x: 50, y: 0, width: 50, height: 100, maxEdge: 32, mode: "dark" });
    if (converted.width !== 32 || converted.height !== 32 || converted.blob.type !== "image/png") {
      throw Error("unexpected dimensions or type");
    }
    const decoded = await createImageBitmap(converted.blob);
    const view = document.createElement("canvas");
    view.width = decoded.width; view.height = decoded.height;
    const target = view.getContext("2d"); target.drawImage(decoded, 0, 0); decoded.close();
    const [r, g, b, a] = target.getImageData(16, 16, 1, 1).data;
    if (Math.abs(r - 85) > 2 || Math.abs(g - 85) > 2 ||
        Math.abs(b - 85) > 2 || Math.abs(a - 128) > 1) throw Error("unexpected pixels " + [r,g,b,a]);
    result.textContent = "PASS: original PNG -> crop -> downscale -> dark tone -> PNG, alpha retained";
  } catch (error) { result.textContent = "FAIL: " + error.message; }
})();
