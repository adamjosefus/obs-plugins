// Tries the built panel in a real browser, against the demo server.
// usage: node e2e/panel.ts <demo binary>
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { chromium } from "playwright-core";

const [demoPath] = process.argv.slice(2);
if (!demoPath) throw new Error("usage: node e2e/panel.ts <demo binary>");

const demo = spawn(demoPath, ["dist/index.html"], { stdio: ["ignore", "pipe", "inherit"] });
const [line] = await once(demo.stdout, "data");
const browser = await chromium.launch({ channel: "chrome" });

try {
  const page = await browser.newPage({ viewport: { width: 1100, height: 620 } });
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  await page.goto(String(line).trim());

  const values = () => page.locator(".slider output").allInnerTexts();
  const drag = async (index: number, dx: number, dy: number) => {
    const box = await page.locator(".handle circle:not(.reach)").nth(index).boundingBox();
    assert.ok(box);
    const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y + dy, { steps: 20 });
    await page.mouse.up();
  };

  await page.locator(".handle").first().waitFor();
  assert.deepEqual(await values(), ["850 Hz", "−4,5 dB", "1,40"]);
  await page.waitForFunction(() => (document.querySelector(".spectrum")?.getAttribute("d")?.length ?? 0) > 100);

  await drag(3, -120, -60);
  const dragged = await values();
  assert.equal(dragged[1], "+9,5 dB");
  // Reload: the value must come from the server, so the change really arrived.
  await page.waitForTimeout(300);
  await page.reload();
  await page.locator(".bands button").nth(3).click();
  assert.deepEqual(await values(), dragged);

  await page.locator(".handle").nth(3).dblclick();
  assert.equal((await values())[1], "0,0 dB");

  await page.locator(".switch").click();
  await page.locator(".switch", { hasText: "Vypnuto" }).waitFor();

  await page.getByRole("button", { name: "Kompresor" }).click();
  await page.locator(".comp").waitFor();
  // Demo settings: threshold -26 dB, ratio 4, makeup 6 dB. The graph is 60 dB high.
  const graph = await page.locator(".graph").boundingBox();
  assert.ok(graph);
  await drag(1, 0, -40);
  const rise = 26 / 4 + (40 * 60) / graph.height;
  assert.equal((await values())[1], `${(26 / rise).toFixed(1).replace(".", ",")} : 1`);

  // Arrow keys move sliders that snap to whole values too.
  const threshold = page.locator(".slider input").first();
  await threshold.press("ArrowRight");
  assert.equal((await values())[0], "−25 dB");
  // A change made elsewhere right after ours shows up in the end.
  await page.waitForTimeout(200);
  await page.evaluate(() =>
    fetch("/set?source=mic&kind=comp&threshold=-50", { method: "POST", headers: { "X-Sound-Desk": "1" } }),
  );
  await page.locator(".slider output", { hasText: "−50 dB" }).waitFor({ timeout: 3000 });

  await page.locator("select").selectOption("guest");
  await page.getByRole("button", { name: "Přidat kompresor" }).click();
  await page.locator(".comp").waitFor();

  demo.kill();
  await page.getByText("OBS neodpovídá").waitFor();
  assert.deepEqual(problems.filter((p) => !p.includes("ERR_")), []);
  console.log("PANEL PASSED");
} finally {
  await browser.close();
  demo.kill();
}
