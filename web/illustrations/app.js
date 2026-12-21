(() => {
  "use strict";
  const { MIB, checkSettings, processBlob } = globalThis.IllustrationCore;
  const form = document.querySelector("form");
  const files = document.getElementById("files");
  const button = document.getElementById("run");
  const status = document.getElementById("status");
  const list = document.getElementById("results");
  const urls = [];
  const dropUrls = () => { for (const url of urls.splice(0)) URL.revokeObjectURL(url); };
  window.addEventListener("pagehide", dropUrls);
  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (button.disabled) return;
    const input = [...files.files];
    try {
      if (!input.length || input.length > 12) throw Error("请选择 1 至 12 张图片");
      if (input.reduce((sum, file) => sum + file.size, 0) > 96 * MIB) throw Error("一批图片总大小不能超过 96 MiB");
      const data = new FormData(form);
      const fields = ["x", "y", "width", "height", "maxEdge"];
      const settings = checkSettings(Object.fromEntries([
        ...fields.map(key => [key, Number(data.get(key))]),
        ["mode", data.get("mode")],
      ]));
      button.disabled = files.disabled = true;
      list.replaceChildren();
      dropUrls();
      let done = 0;
      let totalBytes = 0;
      for (const [i, file] of input.entries()) {
        status.textContent = "处理中：" + (i + 1) + " / " + input.length;
        const row = document.createElement("li");
        const details = document.createElement("div");
        const title = document.createElement("strong");
        title.textContent = file.name;
        const note = document.createElement("p");
        details.append(title, note);
        row.append(details);
        list.append(row);
        try {
          const png = await processBlob(file, settings);
          if (png.blob.size > 96 * MIB - totalBytes) throw Error("本批输出超过 96 MiB，请减小最长边或分批");
          totalBytes += png.blob.size;
          const url = URL.createObjectURL(png.blob);
          urls.push(url);
          const download = document.createElement("a");
          download.href = url;
          download.download = (file.name.replace(/\.[^.]*$/, "").replace(/[<>:"/\\|?*]/g, "_") || "插图") + "-处理.png";
          download.textContent = "下载 PNG";
          download.setAttribute("aria-label", "下载 " + file.name + " 的处理图");
          const preview = document.createElement("img");
          preview.src = url;
          preview.alt = file.name + " 的处理后预览";
          preview.loading = "lazy";
          note.textContent = png.width + " × " + png.height + " 像素";
          row.append(download, preview);
          done++;
        } catch (error) {
          note.textContent = "未处理：" + (error.message || "解码失败");
          note.className = "error";
        }
      }
      status.textContent = "完成 " + done + " / " + input.length + " 张。请选择需要下载的结果。";
      status.className = "";
    } catch (error) {
      status.textContent = error.message;
      status.className = "error";
    } finally {
      button.disabled = files.disabled = false;
    }
  });
})();
