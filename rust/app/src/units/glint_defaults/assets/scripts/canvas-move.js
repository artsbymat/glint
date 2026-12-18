const boardSelector = ".canvas-container[data-glint-canvas-move]";
const states = new WeakMap();
const initialized = new WeakSet();
const nodeSelector = ":scope > .canvas-viewport > .canvas-nodes > .canvas-node";
const interactiveContent = "a, button, input, select, textarea, summary, iframe, audio, video, [contenteditable=true]";
const viewEvents = ["wheel", "gesturestart", "gesturechange", "touchstart", "touchmove"];
let drag;

function anchor(node, other, side) {
  const x = node.x + node.width / 2;
  const y = node.y + node.height / 2;
  if (!["left", "right", "top", "bottom"].includes(side)) {
    const dx = other.x + other.width / 2 - x;
    const dy = other.y + other.height / 2 - y;
    side = Math.abs(dx) / (node.width / 2) > Math.abs(dy) / (node.height / 2)
      ? (dx > 0 ? "right" : "left")
      : (dy > 0 ? "bottom" : "top");
  }
  switch (side) {
    case "left": return [[node.x, y], [-1, 0]];
    case "right": return [[node.x + node.width, y], [1, 0]];
    case "bottom": return [[x, node.y + node.height], [0, 1]];
    default: return [[x, node.y], [0, -1]];
  }
}

const shift = (point, direction, distance) => point.map((value, i) => value + direction[i] * distance);
const round = (value) => Math.round(value * 100) / 100;
const point = (values) => values.map(round).join(" ");

function updateEdge({ element, from, to }) {
  // Match the curve used by navigation-rs for the initial SVG.
  const [a, da] = anchor(from, to, element.dataset.fromSide);
  const [b, db] = anchor(to, from, element.dataset.toSide);
  const start = shift(a, da, 7);
  const end = shift(b, db, 7);
  const length = Math.min(150, Math.max(70, Math.hypot(end[0] - start[0], end[1] - start[1]) / 2));
  const c = shift(start, da, length);
  const d = shift(end, db, length);
  element.querySelector(":scope > path").setAttribute(
    "d", `M ${point(a)} L ${point(start)} C ${point(c)}, ${point(d)}, ${point(end)} L ${point(b)}`,
  );
  const label = element.querySelector(".canvas-edge-label");
  if (label) {
    const [x, y] = start.map((value, i) => round((value + 3 * c[i] + 3 * d[i] + end[i]) / 8));
    const background = element.querySelector(".canvas-edge-label-bg");
    label.setAttribute("x", x);
    label.setAttribute("y", y);
    background.setAttribute("x", x - Number(background.getAttribute("width")) / 2);
    background.setAttribute("y", y - 20);
  }
}

function stateFor(board) {
  if (states.has(board)) return states.get(board);
  const viewport = board.querySelector(":scope > .canvas-viewport");
  const elements = viewport.querySelectorAll(":scope > .canvas-nodes > .canvas-node");
  const nodes = Array.from(elements, (element) => {
    const [x, y, width, height] = ["left", "top", "width", "height"].map((key) => parseFloat(element.style[key]));
    return { element, x, y, width, height, startX: x, startY: y, edges: [] };
  });
  const byId = new Map(nodes.map((node) => [node.element.dataset.nodeId, node]));
  const byElement = new Map(nodes.map((node) => [node.element, node]));
  for (const element of viewport.querySelectorAll(":scope > .canvas-edges > .canvas-edge")) {
    const from = byId.get(element.dataset.from);
    const to = byId.get(element.dataset.to);
    if (!from || !to) continue;
    const edge = { element, from, to };
    from.edges.push(edge);
    if (to !== from) to.edges.push(edge);
  }
  const state = { board, viewport, nodes, byElement };
  states.set(board, state);
  return state;
}

function movedNodes(state, node) {
  if (!node.element.classList.contains("canvas-node-group")) return [node];
  return state.nodes.filter((item) =>
    item.x >= node.x && item.y >= node.y &&
    item.x + item.width <= node.x + node.width &&
    item.y + item.height <= node.y + node.height,
  );
}

const snapshot = (nodes) => nodes.map((node) => ({ node, x: node.x, y: node.y }));

function move(state, positions, dx, dy) {
  const edges = new Set();
  for (const { node, x, y } of positions) {
    node.x = x + dx;
    node.y = y + dy;
    node.element.style.left = `${node.x}px`;
    node.element.style.top = `${node.y}px`;
    for (const edge of node.edges) edges.add(edge);
  }
  for (const edge of edges) updateEdge(edge);
  state.board.toggleAttribute(
    "data-glint-canvas-moved",
    state.nodes.some((node) => node.x !== node.startX || node.y !== node.startY),
  );
}

function select(state, node) {
  state.selected?.element.removeAttribute("data-glint-canvas-selected");
  state.selected = node;
  node?.element.setAttribute("data-glint-canvas-selected", "");
}

function targetFor(element) {
  const board = element.closest(".canvas-container");
  if (!board?.matches(`${boardSelector}[data-interactive="true"]`)) return;
  const state = stateFor(board);
  const node = state.byElement.get(element.closest(".canvas-node"));
  if (node) return { state, node };
}

function finish(cancel) {
  if (!drag) return;
  const { state, positions, surface, pointer } = drag;
  drag = undefined;
  state.board.removeAttribute("data-glint-canvas-dragging");
  for (const type of viewEvents) state.board.removeEventListener(type, keepViewStill, true);
  if (cancel) move(state, positions, 0, 0);
  if (surface.hasPointerCapture(pointer)) surface.releasePointerCapture(pointer);
}

function keepViewStill(event) {
  if (event.cancelable) event.preventDefault();
  event.stopPropagation();
}

function selectOrDrag(event) {
  if (drag || event.button !== 0 || !event.isPrimary) return;
  const target = targetFor(event.target);
  if (!target || target.node.element !== event.currentTarget) return;
  const { state, node } = target;
  const title = node.element.querySelector(":scope > .glint-canvas-group-title");
  if (title && !title.contains(event.target)) return;
  // Let the card handle its own gestures before they reach the viewport pan listener.
  event.stopPropagation();
  if (!title && event.target.closest(interactiveContent)) return;
  const content = event.target.closest(".canvas-node-content");
  if (content && content.scrollHeight > content.clientHeight &&
      event.clientX >= content.getBoundingClientRect().right - 16) return;
  if (!title && event.shiftKey) return;

  const wasSelected = state.selected === node;
  const surface = title ?? node.element;
  event.preventDefault();
  select(state, node);
  surface.focus({ preventScroll: true });
  if (!title && !wasSelected) return;

  const scale = state.viewport.getBoundingClientRect().width / parseFloat(state.viewport.style.width);
  if (!Number.isFinite(scale) || scale <= 0) return;
  surface.setPointerCapture(event.pointerId);
  drag = {
    state, surface, scale, positions: snapshot(movedNodes(state, node)),
    pointer: event.pointerId, x: event.clientX, y: event.clientY,
  };
  state.board.setAttribute("data-glint-canvas-dragging", "");
  for (const type of viewEvents) {
    state.board.addEventListener(type, keepViewStill, { capture: true, passive: false });
  }
}

document.addEventListener("pointermove", (event) => {
  if (event.pointerId !== drag?.pointer) return;
  const dx = Math.round((event.clientX - drag.x) / drag.scale);
  const dy = Math.round((event.clientY - drag.y) / drag.scale);
  move(drag.state, drag.positions, dx, dy);
});

document.addEventListener("pointerup", (event) => {
  if (event.pointerId === drag?.pointer) finish(false);
});

for (const type of ["pointercancel", "lostpointercapture"]) {
  document.addEventListener(type, (event) => {
    if (event.pointerId === drag?.pointer) finish(true);
  });
}

const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
document.addEventListener("keydown", (event) => {
  if (drag && event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    finish(true);
    return;
  }
  const target = targetFor(event.target);
  const direction = Object.hasOwn(arrows, event.key) ? arrows[event.key] : undefined;
  if (!target || !direction || drag || event.altKey || event.ctrlKey || event.metaKey) return;
  const surface = target.node.element.querySelector(":scope > .glint-canvas-group-title") ?? target.node.element;
  if (event.target !== surface) return;
  event.preventDefault();
  event.stopPropagation();
  const step = event.shiftKey ? 50 : 10;
  const { state, node } = target;
  move(state, snapshot(movedNodes(state, node)), direction[0] * step, direction[1] * step);
}, true);

document.addEventListener("click", (event) => {
  const board = event.target.closest?.(".canvas-container");
  const state = states.get(board);
  if (!state) return;
  if (event.target.closest(".canvas-reset-view")) {
    if (drag?.state === state) finish(true);
    move(state, state.nodes.map((node) => ({ node, x: node.startX, y: node.startY })), 0, 0);
    select(state, undefined);
  } else {
    const node = event.target.closest(".canvas-node");
    if (!node || (node.classList.contains("canvas-node-group") &&
        !event.target.closest(".glint-canvas-group-title"))) {
      select(state, undefined);
    }
  }
}, true);

function setUpNodes() {
  for (const board of document.querySelectorAll(boardSelector)) {
    const interactive = board.dataset.interactive === "true";
    for (const node of board.querySelectorAll(nodeSelector)) {
      const title = node.querySelector(":scope > .glint-canvas-group-title");
      if (title) title.disabled = !interactive;
      else node.tabIndex = interactive ? 0 : -1;
      if (initialized.has(node)) continue;
      initialized.add(node);
      node.addEventListener("pointerdown", selectOrDrag);
      (title ?? node).addEventListener("focus", (event) => {
        const target = targetFor(event.target);
        if (target) select(target.state, target.node);
      });
    }
  }
}

function refreshNodes() {
  if (drag && !drag.surface.isConnected) finish(true);
  // Read the interaction flag after the upstream Canvas handlers run.
  queueMicrotask(setUpNodes);
}

document.addEventListener("nav", refreshNodes);
document.addEventListener("render", refreshNodes);
setUpNodes();
