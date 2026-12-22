// The chat and the tab's own terminals in one place: a layout holds both in a stack, and a tab shows one of them.
//   { "id": "chat-view", "type": "stack", "active": "main", "children": [
//     { "id": "chat-view-chat", "type": "block", "content": { "mod": "flockbook-chat", "props": { "view": "panel" } } },
//     { "id": "main", ... the layout's { "tab": "active" } block, with the id its layout options name } ] }
// The agent stays in its terminal either way: only what is drawn changes. Herdr has one stack for all tabs, so the
// panel (packages/flockbook-chat) selects the shown tab's own choice each time the tab changes.
import { layout, run, shared, setShared } from "herdr";

export const STACK = "chat-view", CHAT = "chat-view-chat";
// The ids of the tabs shown as a chat, oldest first. Any other tab shows its terminals.
export const KEY_CHATS = "flockbook.chatview.tabs";
const KEPT = 200;

const find = (node, id) => {
  if (!node || typeof node !== "object") return null;
  if (node.id === id) return node;
  for (const c of node.children ?? []) { const hit = find(c, id); if (hit) return hit; }
  return null;
};
export const chatStack = () => find(layout(), STACK);
export const chatShown = () => chatStack()?.active === CHAT;
export const prefersChat = (tab) => Boolean(tab && (shared(KEY_CHATS) ?? []).includes(tab.id));

export function showChatView(chat) {
  const stack = chatStack();
  const child = chat ? CHAT : stack?.children?.find((c) => c.id !== CHAT)?.id;
  if (child && stack.active !== child) run("layout.select", { stack: STACK, child });
}

export function rememberView(tab, chat) {
  if (!tab || !chatStack()) return;
  const rest = (shared(KEY_CHATS) ?? []).filter((id) => id !== tab.id);
  setShared(KEY_CHATS, chat ? [...rest, tab.id].slice(-KEPT) : rest);
}

export function chooseChatView(tab, chat) {
  rememberView(tab, chat);
  if (tab) showChatView(chat);
}
