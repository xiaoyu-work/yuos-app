const CHAT_HOST = "com.yuos.browser_chat";
const MAX_MESSAGES = 20;
const MAX_SAVED_TEXT = 16 * 1024;
const elements = Object.fromEntries([
  "answer-announcement", "composer", "messages", "prompt", "reconnect", "send", "status", "stop", "transcript",
].map((id) => [id, document.getElementById(id)]));

let windowId;
let storageKey;
let ready = false;
let tab = null;
let tabRevision = 0;
let accessPaused = null;
let sessionId;
let messages = [];
let turn;
let stream;
let cancelPort;
let retired = false;

function status(text, error = false) {
  elements.status.textContent = text;
  elements.status.dataset.tone = error ? "error" : "";
}

function updateControls() {
  elements.messages.setAttribute("aria-busy", String(Boolean(turn)));
  elements.send.hidden = Boolean(turn);
  elements.send.disabled = !ready || !elements.prompt.value.trim();
  elements.stop.hidden = !turn;
  elements.stop.disabled = Boolean(turn?.stopping);
  elements.reconnect.hidden = !turn?.taskId || Boolean(stream);
}

async function currentTab() {
  const [active] = await chrome.tabs.query({ active: true, windowId });
  if (!active?.url || !Number.isInteger(active.id) || active.incognito || active.pendingUrl) return null;
  const url = new URL(active.url);
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  return { tab_id: active.id, page_url: url.origin };
}

async function refreshTab() {
  if (windowId === undefined) return;
  const revision = ++tabRevision;
  let next;
  try { next = await currentTab(); } catch (_) { next = null; }
  if (revision !== tabRevision) return;
  tab = next;
  updateControls();
}

function saveChat() {
  if (retired) return;
  chrome.storage.session.set({
    [storageKey]: {
      sessionId,
      messages: messages.map(({ role, text }) => ({ role, text: text.slice(0, MAX_SAVED_TEXT) })),
      turn: turn && { taskId: turn.taskId, stopping: turn.stopping },
    },
  }).catch(() => {});
}

function showMessages() {
  elements.messages.replaceChildren(...messages.map(({ role, text }) => {
    const row = document.createElement("div");
    row.className = `message ${role}`;
    row.setAttribute("role", "article");
    row.setAttribute("aria-label", role === "user" ? "You" : "AI");
    row.textContent = text;
    row.hidden = !text;
    return row;
  }));
  elements.transcript.scrollTop = elements.transcript.scrollHeight;
}

function showAnswer(text) {
  const view = elements.transcript;
  const atBottom = view.scrollHeight - view.scrollTop - view.clientHeight < 40;
  messages.at(-1).text = text;
  elements.messages.lastElementChild.hidden = !text;
  elements.messages.lastElementChild.textContent = text;
  if (atBottom) view.scrollTop = view.scrollHeight;
}

function finish(text, error = false) {
  const connection = stream;
  const cancellation = cancelPort;
  stream = undefined;
  cancelPort = undefined;
  if (!messages.at(-1)?.text) {
    messages.pop();
    showMessages();
  }
  turn = undefined;
  const answer = messages.at(-1);
  elements["answer-announcement"].textContent = answer?.role === "assistant" && answer.text ?
    `${text || "Response complete."} AI: ${answer.text}` : "";
  connection?.disconnect();
  cancellation?.disconnect();
  saveChat();
  status(text, error);
  updateControls();
}

function interrupted(message) {
  if (!turn.taskId) {
    finish(message, true);
    return;
  }
  const connection = stream;
  stream = undefined;
  connection?.disconnect();
  status(`${message} Reconnect to the same task.`, true);
  updateControls();
}

const MAX_STEPS = 40;
const MAX_RESULT_CHARS = 2000;
const MAX_PAYLOAD_BYTES = 60 * 1024;

function clip(text) {
  return text.length > MAX_RESULT_CHARS ? `${text.slice(0, MAX_RESULT_CHARS)}...` : text;
}

function assistRequest(payload) {
  const encoder = new TextEncoder();
  while (payload.tool_turns.length > 1
    && encoder.encode(JSON.stringify({ action: "assist", payload })).length > MAX_PAYLOAD_BYTES) {
    payload.tool_turns = payload.tool_turns.slice(1);
  }
  return { action: "assist", payload };
}

function openStream(request) {
  let connection;
  try {
    connection = chrome.runtime.connectNative(CHAT_HOST);
    stream = connection;
    connection.onMessage.addListener(async ({ event, data }) => {
      if (stream !== connection || !turn) return;
      if (event === "assistant_turn") {
        connection.disconnect();
        stream = undefined;
        if (turn.stopping) {
          finish("Stopped.");
          return;
        }
        if (data?.error) {
          finish(data.error, true);
          return;
        }
        const toolCalls = Array.isArray(data?.tool_calls) ? data.tool_calls : [];
        if (toolCalls.length > 0 && turn.stepCount >= MAX_STEPS) {
          showAnswer(`${data?.text || ""}\n\nStopped after ${MAX_STEPS} steps.`.trim());
          finish("");
          return;
        }
        if (toolCalls.length > 0) {
          turn.stepCount += 1;
          if (data.text) showAnswer(data.text);
          const results = [];
          for (const call of toolCalls) {
            if (turn.stopping) {
              finish("Stopped.");
              return;
            }
            status(`Step ${turn.stepCount}: ${call.name}...`);
            try {
              const resp = await chrome.runtime.sendMessage({
                browserAction: call.name,
                args: { ...(call.input || {}), windowId },
              });
              if (resp && resp.ok) {
                results.push({ id: call.id, content: clip(JSON.stringify(resp.result ?? {})) });
              } else {
                results.push({
                  id: call.id,
                  content: JSON.stringify({ error: resp?.error || "Browser action failed" }),
                  is_error: true,
                });
              }
            } catch (err) {
              results.push({
                id: call.id,
                content: JSON.stringify({ error: err?.message || String(err) }),
                is_error: true,
              });
            }
          }
          await refreshTab();
          const turnRecord = {
            calls: toolCalls.map((c) => ({ id: c.id, name: c.name, input: c.input || {} })),
            results,
          };
          if (data.provider_state) turnRecord.provider_state = data.provider_state;
          if (data.text) turnRecord.text = data.text;
          turn.toolTurns = [...(turn.toolTurns || []), turnRecord];
          const nextContext = await fetchPageContext(!accessPaused);
          if (turn.stopping) {
            finish("Stopped.");
            return;
          }
          const request = assistRequest({
            prompt: turn.prompt,
            history: turn.history,
            page_context: nextContext.active_tab,
            tabs: nextContext.tabs,
            tool_turns: turn.toolTurns,
          });
          turn.toolTurns = request.payload.tool_turns;
          openStream(request);
          return;
        }
        showAnswer(data?.text || turn.answer || "Done.");
        finish("");
        return;
      }
      switch (event) {
        case "task":
          if (turn.taskId && turn.taskId !== data.task_id) {
            interrupted("Received a different task.");
            return;
          }
          turn.taskId = data.task_id;
          sessionId = data.session_id || sessionId;
          saveChat();
          if (turn.stopping) requestCancel();
          break;
        case "task_status":
          turn.status = data.status;
          if (turn.stopping) break;
          status({
            pending: "Queued...",
            running: "Working...",
            waiting_approval: "Waiting for approval...",
          }[data.status] || "Working...");
          break;
        case "tool_start":
          if (!turn.stopping && turn.status === "running") status(`Using ${data.name || "a tool"}...`);
          break;
        case "delta":
          turn.answer += data.text;
          if (!turn.stopping) showAnswer(turn.answer);
          break;
        case "done":
          showAnswer(data.answer ?? (turn.answer || messages.at(-1).text));
          finish("");
          return;
        case "error":
          if (data.task_status === "cancelled") {
            finish("Stopped.");
          } else if (data.task_status === "error" || !turn.taskId) {
            finish(data.message || "Agent task failed.", true);
          } else {
            interrupted(data.message || "The Agent stream ended.");
          }
          return;
        case "transport_error":
          interrupted(data.message);
          return;
      }
      updateControls();
    });
    connection.onDisconnect.addListener(() => {
      const error = chrome.runtime.lastError;
      if (stream !== connection || !turn) return;
      stream = undefined;
      const message = error
        ? "Chat is unavailable."
        : "The Agent connection closed before returning a result.";
      interrupted(message);
    });
    connection.postMessage(request);
    status(turn.stopping ? "Stopping..." : turn.stepCount ? `Step ${turn.stepCount}: thinking...` : "Connecting...");
    updateControls();
  } catch (_) {
    interrupted("Could not connect.");
  }
}

function streamTask() {
  if (!turn?.taskId || stream) return;
  turn.answer = "";
  if (!turn.stopping) showAnswer("");
  openStream({ action: "stream", task_id: turn.taskId });
}

function requestCancel() {
  if (!turn?.taskId || cancelPort) return;
  const target = turn;

  function cancelFailed(message) {
    if (turn !== target) return;
    target.stopping = false;
    if (target.answer) showAnswer(target.answer);
    saveChat();
    status(message, true);
    updateControls();
  }

  try {
    const connection = chrome.runtime.connectNative(CHAT_HOST);
    cancelPort = connection;
    connection.onMessage.addListener(({ event, data }) => {
      if (cancelPort !== connection) return;
      cancelPort = undefined;
      connection.disconnect();
      if (turn !== target) return;
      if (event !== "cancel") {
        cancelFailed(data.message || "Could not stop the task.");
        return;
      }
      if (!data.cancelled && !data.cancel_requested && !["ok", "error", "cancelled"].includes(data.status)) {
        cancelFailed("Cancellation was not confirmed.");
        return;
      }
      streamTask();
    });
    connection.onDisconnect.addListener(() => {
      void chrome.runtime.lastError;
      if (cancelPort !== connection) return;
      cancelPort = undefined;
      cancelFailed("Could not confirm cancellation. The task may still be running.");
    });
    connection.postMessage({ action: "cancel", task_id: target.taskId });
  } catch (_) {
    cancelPort?.disconnect();
    cancelPort = undefined;
    cancelFailed("Could not stop the task.");
  }
}

async function fetchPageContext(includeTab) {
  try {
    const resp = await chrome.runtime.sendMessage({
      browserAction: "get_context",
      args: { windowId },
    });
    if (resp && resp.ok && resp.result) {
      return {
        active_tab: includeTab ? resp.result.active_tab : null,
        tabs: resp.result.tabs || [],
      };
    }
  } catch (_) {}
  return { active_tab: null, tabs: [] };
}

async function sendMessage(prompt) {
  prompt = prompt.trim();
  if (!ready || !prompt || turn) return;
  if (new TextEncoder().encode(prompt).length > 32 * 1024) {
    status("Message exceeds 32 KiB.", true);
    return;
  }
  const ctx = await fetchPageContext(!accessPaused);
  if (turn) return;
  const priorHistory = messages.slice(-12).map(({ role, text }) => ({ role, text }));
  messages = [
    ...messages.slice(-(MAX_MESSAGES - 2)),
    { role: "user", text: prompt },
    { role: "assistant", text: "" },
  ];
  turn = {
    prompt,
    history: priorHistory,
    toolTurns: [],
    stepCount: 0,
    answer: "",
    stopping: false,
  };
  elements["answer-announcement"].textContent = "";
  if (elements.prompt.value.trim() === prompt) elements.prompt.value = "";
  saveChat();
  showMessages();
  openStream({
    action: "assist",
    payload: {
      prompt,
      history: priorHistory,
      page_context: ctx.active_tab,
      tabs: ctx.tabs,
      tool_turns: [],
    },
  });
}

elements.composer.addEventListener("submit", (event) => {
  event.preventDefault();
  void sendMessage(elements.prompt.value);
});
elements.prompt.addEventListener("input", updateControls);
elements.prompt.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing && ready && !turn) {
    event.preventDefault();
    elements.composer.requestSubmit();
  }
});
elements.stop.addEventListener("click", () => {
  if (!turn || turn.stopping) return;
  turn.stopping = true;
  saveChat();
  status("Stopping...");
  updateControls();
  requestCancel();
});
elements.reconnect.addEventListener("click", streamTask);
chrome.tabs.onActivated.addListener((info) => {
  if (info.windowId === windowId) void refreshTab();
});
chrome.tabs.onUpdated.addListener((_, change, updated) => {
  if (updated.windowId === windowId && updated.active && (change.url || change.status)) void refreshTab();
});
chrome.tabs.onRemoved.addListener((_, info) => {
  if (info.windowId === windowId) void refreshTab();
});
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "session" && changes.browserAccessPaused) {
    accessPaused = Boolean(changes.browserAccessPaused.newValue);
    updateControls();
  }
});

async function initialize() {
  const window = await chrome.windows.getCurrent();
  if (window.incognito) {
    status("Unavailable in private windows.", true);
    return;
  }
  windowId = window.id;
  storageKey = `browserChat:${windowId}`;
  chrome.windows.onRemoved.addListener((id) => {
    if (id === windowId) retired = true;
  });
  const stored = await chrome.storage.session.get([storageKey, "browserAccessPaused"]);
  accessPaused = Boolean(stored.browserAccessPaused);
  if (stored[storageKey]) {
    ({ sessionId, messages, turn } = stored[storageKey]);
    if (turn) turn.answer = "";
  }
  ready = true;
  showMessages();
  await refreshTab();
  if (turn?.taskId) {
    streamTask();
  } else if (turn) {
    finish("No task confirmation was received.", true);
  }
}

initialize().catch(() => status("Could not open chat.", true));
