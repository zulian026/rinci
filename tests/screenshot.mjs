// Screenshot mock berlabel: node tests/screenshot.mjs [out.png] [light]
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const html = readFileSync(join(root, "ui/index.html"), "utf8");
const harness = readFileSync(join(root, "tests/ui-harness.mjs"), "utf8");
const mock = harness.split("const mock = `")[1].split("`;\n\nconst tests")[0];
const light = process.argv[3] === "light";
const tweak = light ? `<script>setTimeout(()=>{document.documentElement.dataset.theme="light";},400);</script>` : "";
const page = html.replace("<script>\nconst invoke", `<script>${mock}</script><script>\nconst invoke`)
  .replace("</body>", `${tweak}</body>`);
const tmp = join(tmpdir(), "rinci-mock.html");
writeFileSync(tmp, page);
const chrome = process.env.CHROME || join(homedir(), "workspace/tools/chrome-for-testing/chrome-linux64/chrome");
execFileSync(chrome, ["--headless=new","--disable-gpu","--no-sandbox","--window-size=1280,760",
  "--virtual-time-budget=8000", `--screenshot=${process.argv[2] || "/tmp/rinci-mock.png"}`, "file://" + tmp],
  { encoding:"utf8", timeout:60000 });
console.log("ok");
