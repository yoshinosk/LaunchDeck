import type { Item } from "@/api/types";
import { library, state } from "@/store/library";

const DRAG_THRESHOLD = 5;
const EDGE_SCROLL = 42;

interface DragSession {
  item: Item;
  source: HTMLElement;
  pointerId: number;
  startX: number;
  startY: number;
  grabX: number;
  grabY: number;
  active: boolean;
  ghost: HTMLElement | null;
  hoverCategory: number | null;
  hoverItem: number | null;
  /** 落点在目标卡片后半段时插到它后面，前半段插到前面。 */
  hoverAfter: boolean;
}

interface DropCard {
  id: number;
  rect: DOMRect;
}

let session: DragSession | null = null;

/** 拖拽结束后浏览器仍会补发一次 click，拦掉它，避免误启动项目或切换分类。 */
function swallowNextClick() {
  const stop = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
  };
  window.addEventListener("click", stop, true);
  window.setTimeout(() => window.removeEventListener("click", stop, true), 0);
}

function createGhost(event: PointerEvent) {
  if (!session) return;
  const rect = session.source.getBoundingClientRect();
  const ghost = session.source.cloneNode(true) as HTMLElement;
  ghost.removeAttribute("data-drop-item");
  ghost.removeAttribute("tabindex");
  ghost.setAttribute("aria-hidden", "true");
  ghost.classList.add("drag-ghost");
  Object.assign(ghost.style, {
    position: "fixed",
    left: "0",
    top: "0",
    width: `${rect.width}px`,
    height: `${rect.height}px`,
    margin: "0",
    zIndex: "9999",
    pointerEvents: "none",
    opacity: "0.92",
    borderRadius: "10px",
    border: "1px solid var(--accent-line)",
    background: "var(--surface)",
    boxShadow: "0 22px 44px rgba(0, 0, 0, 0.45)",
    transform: `translate3d(${event.clientX - session.grabX}px, ${event.clientY - session.grabY}px, 0)`,
  });
  document.body.appendChild(ghost);
  session.ghost = ghost;
}

function activate(event: PointerEvent) {
  if (!session || session.active) return;
  session.active = true;
  state.dragItemId = session.item.id;
  document.body.classList.add("item-dragging");
  createGhost(event);
}

function moveGhost(x: number, y: number) {
  if (!session?.ghost) return;
  session.ghost.style.transform = `translate3d(${x - session.grabX}px, ${y - session.grabY}px, 0)`;
}

/** 收集当前渲染出来的卡片，用几何位置判定落点，避免落在卡片间隙时判定不到。 */
function collectCards(draggedId: number): DropCard[] {
  const area = document.querySelector("[data-item-area]");
  const scope: ParentNode = area ?? document;
  const cards: DropCard[] = [];
  scope.querySelectorAll<HTMLElement>("[data-drop-item]").forEach((el) => {
    const id = Number(el.dataset.dropItem);
    if (!Number.isInteger(id) || id === draggedId) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    cards.push({ id, rect });
  });
  return cards;
}

/** 同一行出现多张卡片即为网格布局，此时左右位置决定插入点。 */
function isMultiColumn(cards: DropCard[]): boolean {
  const rows = new Map<number, number>();
  for (const card of cards) {
    const key = Math.round(card.rect.top / 2) * 2;
    const count = (rows.get(key) ?? 0) + 1;
    if (count > 1) return true;
    rows.set(key, count);
  }
  return false;
}

function resolveHover(x: number, y: number) {
  if (!session) return;
  const hit = document.elementFromPoint(x, y) as HTMLElement | null;
  let category: number | null = null;
  let item: number | null = null;
  let after = false;

  const categoryEl = hit?.closest("[data-drop-category]") as HTMLElement | null;
  if (categoryEl) {
    const id = Number(categoryEl.dataset.dropCategory);
    if (Number.isInteger(id) && library.canDropOnCategory(id)) category = id;
  } else {
    const area = document.querySelector("[data-item-area]") as HTMLElement | null;
    const areaRect = area?.getBoundingClientRect();
    const inArea =
      !areaRect ||
      (x >= areaRect.left && x <= areaRect.right && y >= areaRect.top && y <= areaRect.bottom);
    if (inArea) {
      const cards = collectCards(session.item.id);
      if (cards.length > 0) {
        let first = cards[0];
        let last = cards[0];
        let top = cards[0].rect.top;
        let bottom = cards[0].rect.bottom;
        for (const card of cards) {
          if (
            card.rect.top < first.rect.top ||
            (card.rect.top === first.rect.top && card.rect.left < first.rect.left)
          ) {
            first = card;
          }
          if (
            card.rect.bottom > last.rect.bottom ||
            (card.rect.bottom === last.rect.bottom && card.rect.left > last.rect.left)
          ) {
            last = card;
          }
          top = Math.min(top, card.rect.top);
          bottom = Math.max(bottom, card.rect.bottom);
        }
        if (y < top - 3) {
          // 整个列表上方：插到第一项之前
          item = first.id;
          after = false;
        } else if (y > bottom + 3) {
          // 整个列表下方（含最后一行右侧的空白）：追加到末尾
          item = last.id;
          after = true;
        } else {
          let best = cards[0];
          let bestDistance = Number.POSITIVE_INFINITY;
          for (const card of cards) {
            const dx = Math.max(card.rect.left - x, 0, x - card.rect.right);
            const dy = Math.max(card.rect.top - y, 0, y - card.rect.bottom);
            const distance = dx * dx + dy * dy;
            if (distance < bestDistance) {
              bestDistance = distance;
              best = card;
            }
          }
          item = best.id;
          const centerX = best.rect.left + best.rect.width / 2;
          const centerY = best.rect.top + best.rect.height / 2;
          // 多列网格：指针落在卡片所在的行内时按左右判定，落在行外（行间距）时按上下判定。
          const inRowBand = y >= best.rect.top && y <= best.rect.bottom;
          after = isMultiColumn(cards) && inRowBand ? x > centerX : y > centerY;
        }
      }
    }
  }

  session.hoverAfter = after;
  if (category !== session.hoverCategory) {
    session.hoverCategory = category;
    state.dragOverCategory = category;
  }
  if (item !== session.hoverItem) {
    session.hoverItem = item;
    state.dragOverItem = item;
  }
  state.dragOverAfter = after;
}

/** 指针所在的可滚动容器，网格和侧边栏各自滚各自的。 */
function scrollableAncestor(element: Element | null): HTMLElement | null {
  let node: Element | null = element;
  while (node && node instanceof HTMLElement) {
    const style = window.getComputedStyle(node);
    if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 1) {
      return node;
    }
    node = node.parentElement;
  }
  return null;
}

function autoScroll(x: number, y: number) {
  const el =
    scrollableAncestor(document.elementFromPoint(x, y)) ??
    (document.querySelector("[data-item-area]") as HTMLElement | null);
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return;
  if (y < rect.top + EDGE_SCROLL) el.scrollTop -= 12;
  else if (y > rect.bottom - EDGE_SCROLL) el.scrollTop += 12;
}

function onPointerMove(event: PointerEvent) {
  if (!session || event.pointerId !== session.pointerId) return;
  if (event.buttons === 0) {
    cancelItemDrag();
    return;
  }
  if (!session.active) {
    const dx = Math.abs(event.clientX - session.startX);
    const dy = Math.abs(event.clientY - session.startY);
    if (dx < DRAG_THRESHOLD && dy < DRAG_THRESHOLD) return;
    activate(event);
  }
  moveGhost(event.clientX, event.clientY);
  resolveHover(event.clientX, event.clientY);
  autoScroll(event.clientX, event.clientY);
}

function onPointerUp(event: PointerEvent) {
  if (!session || event.pointerId !== session.pointerId) return;
  const current = session;
  if (!current.active) {
    cleanup();
    return;
  }
  // 快速拖拽时最后一次 pointermove 可能还没跟上，用落点坐标补齐判定。
  resolveHover(event.clientX, event.clientY);
  const { item, hoverCategory, hoverItem, hoverAfter } = current;
  cleanup();
  swallowNextClick();
  if (hoverCategory !== null) {
    void library.dropItemOnCategory(item.id, hoverCategory);
  } else if (hoverItem !== null) {
    void library.dropItemOnItem(item.id, hoverItem, hoverAfter);
  }
}

function onKeyDown(event: KeyboardEvent) {
  if (event.key !== "Escape" || !session) return;
  event.preventDefault();
  event.stopPropagation();
  cancelItemDrag();
}

function cleanup() {
  if (!session) return;
  session.ghost?.remove();
  session = null;
  window.removeEventListener("pointermove", onPointerMove, true);
  window.removeEventListener("pointerup", onPointerUp, true);
  window.removeEventListener("pointercancel", cancelItemDrag, true);
  window.removeEventListener("blur", cancelItemDrag);
  document.removeEventListener("keydown", onKeyDown, true);
  state.dragItemId = null;
  state.dragOverCategory = null;
  state.dragOverItem = null;
  state.dragOverAfter = false;
  document.body.classList.remove("item-dragging");
}

function cancelItemDrag() {
  if (!session) return;
  const wasActive = session.active;
  cleanup();
  if (wasActive) swallowNextClick();
}

/** 指针按下时登记一次潜在的拖拽；移动超过阈值后才真正进入拖拽状态。 */
export function beginItemDrag(event: PointerEvent, item: Item) {
  if (event.pointerType !== "mouse" || event.button !== 0) return;
  if (session || state.batchMode) return;
  if (!library.canModifyItem(item)) return;
  const source = event.currentTarget as HTMLElement | null;
  if (!source) return;
  const rect = source.getBoundingClientRect();
  session = {
    item,
    source,
    pointerId: event.pointerId,
    startX: event.clientX,
    startY: event.clientY,
    grabX: event.clientX - rect.left,
    grabY: event.clientY - rect.top,
    active: false,
    ghost: null,
    hoverCategory: null,
    hoverItem: null,
    hoverAfter: false,
  };
  window.addEventListener("pointermove", onPointerMove, true);
  window.addEventListener("pointerup", onPointerUp, true);
  window.addEventListener("pointercancel", cancelItemDrag, true);
  window.addEventListener("blur", cancelItemDrag);
  document.addEventListener("keydown", onKeyDown, true);
}
