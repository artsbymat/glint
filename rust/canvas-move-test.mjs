// Serve a Glint project containing fixtures/canvas-move/content, then pass its base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = process.argv[2];
assert(base, "Expected the URL of the served Canvas fixture");
const browser = await chromium.launch();

const board = (page) => page.locator(".canvas-container[data-interactive=true]").first();
const card = (canvas, id) => canvas.locator(`[data-node-id="${id}"]`);
const position = (canvas, id) => canvas.locator(`[data-node-id="${id}"]`).evaluate((node) =>
  [parseFloat(node.style.left), parseFloat(node.style.top)]);
const path = (canvas) => canvas.locator("[data-edge-id=connected] > path").getAttribute("d");
const label = (canvas) => canvas.locator(".canvas-edge-label").evaluate((element) => element.style.left);
async function assertLabelOnLine(canvas) {
  const [x, y] = await canvas.evaluate((element) => {
    const line = element.querySelector("[data-edge-id=connected] > path");
    const middle = line.getPointAtLength(line.getTotalLength() / 2).matrixTransform(line.getScreenCTM());
    const box = element.querySelector(".canvas-edge-label").getBoundingClientRect();
    return [box.x + box.width / 2 - middle.x, box.y + box.height / 2 - middle.y];
  });
  assert.ok(Math.hypot(x, y) < 2, `label is ${x}, ${y} away from the middle of the line`);
}

async function startDrag(page, grip) {
  const bounds = await grip.boundingBox();
  const x = bounds.x + bounds.width / 2;
  const y = bounds.y + bounds.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  return { x, y };
}

try {
  const page = await browser.newPage({ reducedMotion: "reduce", viewport: { width: 1280, height: 860 } });
  await page.goto(new URL("board.canvas.html", base).href);
  const canvas = board(page);
  const inside = card(canvas, "inside");
  await inside.waitFor();
  assert.equal(await inside.locator("button").count(), 0);
  await canvas.locator(".canvas-zoom-out").click();
  const viewport = canvas.locator(".canvas-viewport");
  const transform = await viewport.evaluate((element) => element.style.transform);
  const scale = await viewport.evaluate((element) => new DOMMatrix(getComputedStyle(element).transform).a);
  const original = await position(canvas, "inside");
  const originalPath = await path(canvas);
  const originalLabel = await label(canvas);
  await assertLabelOnLine(canvas);
  const first = await startDrag(page, inside);
  await page.mouse.move(first.x + 45, first.y + 20);
  await page.mouse.up();
  assert.deepEqual(await position(canvas, "inside"), original);
  assert.notEqual(await inside.getAttribute("data-glint-canvas-selected"), null);
  assert.notEqual(await inside.evaluate((element) => getComputedStyle(element).outlineWidth), "0px");
  const mouse = await startDrag(page, inside);
  await page.mouse.move(mouse.x + 80, mouse.y + 40);
  assert.deepEqual(await position(canvas, "inside"), [
    original[0] + Math.round(80 / scale), original[1] + Math.round(40 / scale),
  ]);
  assert.notEqual(await path(canvas), originalPath);
  assert.notEqual(await label(canvas), originalLabel);
  await assertLabelOnLine(canvas);
  assert.equal(await viewport.evaluate((element) => element.style.transform), transform);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  assert.deepEqual(await position(canvas, "inside"), original);
  assert.equal(await path(canvas), originalPath);

  const group = card(canvas, "group").getByRole("button", { name: "Group", exact: true });
  const outside = await position(canvas, "outside");
  const overlap = await position(canvas, "overlap");
  const titleDrag = await startDrag(page, group);
  await page.mouse.move(titleDrag.x + 55, titleDrag.y);
  await page.mouse.up();
  const groupDelta = Math.round(55 / scale);
  assert.deepEqual(await position(canvas, "group"), [-240 + groupDelta, -80]);
  // The containing group moves only the nodes fully inside its bounds.
  assert.deepEqual(await position(canvas, "inside"), [original[0] + groupDelta, original[1]]);
  assert.deepEqual(await position(canvas, "outside"), outside);
  assert.deepEqual(await position(canvas, "overlap"), overlap);
  await canvas.locator(".canvas-reset-view").click();
  assert.deepEqual(await position(canvas, "inside"), original);
  assert.deepEqual(await position(canvas, "group"), [-240, -80]);
  assert.equal(await path(canvas), originalPath);

  await inside.focus();
  for (let step = 0; step < 15; step++) await page.keyboard.press("Shift+ArrowRight");
  assert.deepEqual(await position(canvas, "inside"), [original[0] + 750, original[1]]);
  assert.equal(await canvas.locator(".canvas-edges").evaluate((element) => getComputedStyle(element).overflow), "visible");
  await canvas.locator(".canvas-reset-view").click();
  assert.deepEqual(await position(canvas, "inside"), original);

  await inside.click();
  const text = await inside.locator(".canvas-node-content p").evaluate((paragraph) => {
    const range = document.createRange();
    range.selectNodeContents(paragraph);
    return range.getBoundingClientRect().toJSON();
  });
  await page.keyboard.down("Shift");
  await page.mouse.move(text.left + 1, text.top + text.height / 2);
  await page.mouse.down();
  await page.mouse.move(text.right - 1, text.top + text.height / 2);
  await page.mouse.up();
  await page.keyboard.up("Shift");
  assert.match(await page.evaluate(() => window.getSelection().toString()), /Inside the group/);
  assert.deepEqual(await position(canvas, "inside"), original);

  const box = await canvas.boundingBox();
  const panStart = await viewport.evaluate((element) => element.style.transform);
  await page.mouse.move(box.x + 8, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 32, box.y + box.height / 2);
  await page.mouse.up();
  assert.notEqual(await viewport.evaluate((element) => element.style.transform), panStart);

  await page.goto(base);
  const embeds = page.locator(".canvas-container[data-interactive=true]");
  await embeds.nth(1).waitFor();
  await card(embeds.first(), "inside").focus();
  await page.keyboard.press("ArrowDown");
  assert.deepEqual(await position(embeds.first(), "inside"), [original[0], original[1] + 10]);
  assert.deepEqual(await position(embeds.nth(1), "inside"), original);
  const staticBoard = page.locator(".canvas-container[data-interactive=false]");
  assert.equal(await card(staticBoard, "inside").getAttribute("tabindex"), "-1");
  assert.equal(await card(staticBoard, "group").getByRole("button", { name: "Group" }).isEnabled(), false);
  await page.reload();
  assert.deepEqual(await position(embeds.first(), "inside"), original);

  const touchPage = await browser.newPage({ viewport: { width: 430, height: 932 }, hasTouch: true, isMobile: true });
  await touchPage.goto(new URL("board.canvas.html", base).href);
  const touchCanvas = board(touchPage);
  const touchCard = card(touchCanvas, "inside");
  await touchCard.tap();
  assert.notEqual(await touchCard.getAttribute("data-glint-canvas-selected"), null);
  const touchBounds = await touchCard.boundingBox();
  const touch = await touchPage.context().newCDPSession(touchPage);
  const finger = { x: touchBounds.x + touchBounds.width / 2, y: touchBounds.y + touchBounds.height / 2 };
  await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [finger] });
  await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: finger.x + 45, y: finger.y + 20 }] });
  await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  assert.notDeepEqual(await position(touchCanvas, "inside"), original);
  assert.notEqual(await path(touchCanvas), originalPath);
  console.log("Canvas selection, drag, edges, cancellation, group titles, reset, pan, embeds, reload, and touch passed");
} finally {
  await browser.close();
}
