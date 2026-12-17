import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
// Ejecutar con un perfil desechable y una página local, sin la sesión personal.
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
const dir = mkdtempSync(tmpdir() + "/cap-chrome-");
console.log("CAP_CHROME=" + dir);
const p = spawn(process.env.CHROME || "/opt/google/chrome/chrome", [
  "--headless",
  "--disable-gpu",
  "--disable-background-networking",
  "--no-first-run",
  "--disable-smooth-scrolling",
  "--remote-debugging-port=0",
  "--user-data-dir=" + dir + "/profile",
  "about:blank",
]);
try {
  let port = await new Promise((r, reject) => {
    p.once("error", reject);
    p.once("exit", () => reject(Error("Chrome exited")));
    p.stderr.on("data", (d) => {
      let m = /DevTools listening on ws:\/\/127.0.0.1:(\d+)/.exec(d);
      if (m) r(m[1]);
    });
  });
  let [page] = await fetch(`http://127.0.0.1:${port}/json/list`).then((r) =>
    r.json(),
  );
  let ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  function send(method, params = {}) {
    return new Promise((r) => {
      ws.onmessage = (e) => {
        let m = JSON.parse(e.data);
        if (m.id === id) r(m.result);
      };
      ws.send(JSON.stringify({ id: ++id, method, params }));
    });
  }
  let ev = async (expression) =>
    (await send("Runtime.evaluate", { expression })).result.value;
  await send("Emulation.setDeviceMetricsOverride", {
    width: 960,
    height: 720,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await ev(
    `document.body.style="margin:0;font:18px/36px sans-serif";document.body.innerHTML=Array.from({length:120},(_,i)=>'<div style="background:hsl('+i*7+' 30% 95%);padding-left:50px">Capturador · línea '+i+' · contenido de prueba en Chrome</div>').join("")`,
  );
  for (let i = 0; i < 13; i++) {
    if (i)
      for (let type of ["rawKeyDown", "keyUp"])
        await send("Input.dispatchKeyEvent", {
          type,
          key: "ArrowDown",
          code: "ArrowDown",
          windowsVirtualKeyCode: 40,
          nativeVirtualKeyCode: 108,
        });
    let shot = await send("Page.captureScreenshot");
    writeFileSync(`${dir}/${i}.png`, Buffer.from(shot.data, "base64"));
    console.log(i, await ev("scrollY"));
  }
  await ev("scrollTo(0,0)");
  let shot = await send("Page.captureScreenshot", {
    clip: { x: 0, y: 0, width: 960, height: 1200, scale: 1 },
    captureBeyondViewport: true,
  });
  writeFileSync(dir + "/expected.png", Buffer.from(shot.data, "base64"));
  ws.close();
} finally {
  p.kill();
}
