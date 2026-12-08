// The window's part of the journal (logs/app.log in the state folder): every
// JavaScript error, every rejected promise left unhandled, and every error
// toast the person saw, with the screen they were on. Loaded after the other
// scripts, so it wraps their `toast`.
(() => {
  const send = (level, message, extra) => {
    const screen = document.querySelector("nav .active, .tabs .active, [aria-selected='true']")?.textContent?.trim() || "";
    const context = { screen, ...(extra || {}) };
    try {
      invoke("ui_log", { level, message: String(message).slice(0, 4000), context }).catch(() => {});
    } catch (_) { /* outside the app: nothing to write to */ }
  };

  window.addEventListener("error", (e) => {
    send("error", e.message || "script error", { source: e.filename, line: e.lineno, column: e.colno, stack: e.error?.stack });
  });
  window.addEventListener("unhandledrejection", (e) => {
    const reason = e.reason;
    send("error", reason?.message || String(reason), { kind: "unhandled rejection", stack: reason?.stack });
  });

  // What the person was told went wrong.
  const shown = toast;
  toast = function (text, kind = "") {
    if (kind === "bad") send("warn", text, { kind: "toast" });
    return shown(text, kind);
  };

  // Ctrl+Shift+L opens the journal folder.
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.shiftKey && (e.key === "L" || e.key === "l")) {
      e.preventDefault();
      invoke("open_logs").catch((err) => shown(String(err), "bad"));
    }
  });
})();
