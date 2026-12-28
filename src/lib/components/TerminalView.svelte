<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { Terminal, type IDisposable } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import { WebLinksAddon } from "@xterm/addon-web-links";
  import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import "@xterm/xterm/css/xterm.css";
  import { api } from "$lib/api";
  import { isAppShortcut } from "$lib/shortcuts";
  import { isIOS } from "$lib/platform";
  import TerminalKeyBar from "./TerminalKeyBar.svelte";
  import { app } from "$lib/stores/app.svelte";
  import { toast } from "$lib/stores/toast.svelte";
  import { t, tm, tn, type MessageKey } from "$lib/i18n/index.svelte";
  import type { Server, SessionClosedEvent } from "$lib/types";

  let {
    server,
    onSplit,
    onClose,
    canSplit = false,
    canClose = false,
  }: {
    server: Server;
    onSplit?: () => void;
    onClose?: () => void;
    canSplit?: boolean;
    canClose?: boolean;
  } = $props();

  let host: HTMLDivElement;
  let term: Terminal | null = null;
  let fit: FitAddon | null = null;
  let resizeObserver: ResizeObserver | null = null;
  let sessionId: string | null = null;
  /** Bumped per connection attempt; late output of an old session is dropped. */
  let generation = 0;
  let onDataDisposable: IDisposable | null = null;
  let onResizeDisposable: IDisposable | null = null;
  let status = $state<"connecting" | "connected" | "closed" | "error">("connecting");
  let statusDetail = $state<string>("");

  /** Ctrl from the key bar, applied to the next typed character. */
  let ctrl = $state(false);
  /** Connection was lost (no logout, no manual disconnect). */
  let dropped = false;

  function withCtrl(str: string): string {
    if (!ctrl) return str;
    ctrl = false;
    if (str.length !== 1) return str;
    const code = str.toUpperCase().charCodeAt(0);
    return code >= 0x40 && code <= 0x5f ? String.fromCharCode(code & 0x1f) : str;
  }

  /** Text from the top of the visible area to the end of the output. Scrolling
   *  up first therefore picks where the copy starts. */
  function outputFromView(): string {
    if (!term) return "";
    const buf = term.buffer.active;
    let y = buf.viewportY;
    while (y > 0 && buf.getLine(y)?.isWrapped) y--;
    const lines: string[] = [];
    for (; y < buf.length; y++) {
      const line = buf.getLine(y);
      if (!line) break;
      // A line that continues on the next row keeps its trailing spaces.
      const text = line.translateToString(!buf.getLine(y + 1)?.isWrapped);
      if (line.isWrapped && lines.length > 0) lines[lines.length - 1] += text;
      else lines.push(text);
    }
    return lines.join("\n").trimEnd();
  }

  async function copyOutput() {
    const text = term?.getSelection() || outputFromView();
    if (!text) return;
    try {
      await writeText(text);
      toast.success(tn("term.copied", text.split("\n").length));
    } catch (e) {
      toast.error(t("keys.copyFailed", { detail: String(e) }));
    }
  }

  async function pasteClipboard() {
    try {
      const text = await readText();
      ctrl = false;
      if (text) term?.paste(text);
    } catch {
      // iOS reports a declined paste permission as an empty clipboard.
      toast.error(t("term.pasteFailed"));
    }
  }

  function sendArrow(dir: string) {
    if (!term) return;
    term.input(`\x1b${term.modes.applicationCursorKeysMode ? "O" : "["}${dir}`);
  }

  // iOS suspends the app in the background, which kills the connection. The
  // drop may be reported before or shortly after the app is visible again.
  let resumedAt = 0;
  const resumedJustNow = () => Date.now() - resumedAt < 5000;

  function onVisibility() {
    if (!isIOS || document.visibilityState !== "visible") return;
    if (dropped) reconnect();
    else resumedAt = Date.now();
  }

  const encoder = new TextEncoder();

  function encode(bytes: Uint8Array): string {
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  }

  async function teardownSession() {
    generation++;
    onDataDisposable?.dispose();
    onDataDisposable = null;
    onResizeDisposable?.dispose();
    onResizeDisposable = null;
    const sid = sessionId;
    sessionId = null;
    if (sid) {
      try {
        await api.closeSession(sid);
      } catch {}
    }
  }

  function onClosed(ev: SessionClosedEvent) {
    status = "closed";
    dropped = !!ev.error || (ev.exitCode ?? null) === null;
    if (isIOS && dropped && document.visibilityState === "visible" && resumedJustNow()) {
      resumedAt = 0;
      reconnect();
      return;
    }
    statusDetail = ev.error
      ? t("term.error", { detail: tm(ev.error) })
      : ev.exitCode !== null && ev.exitCode !== undefined
        ? t("term.exit", { code: ev.exitCode })
        : t("term.ended");
  }

  async function start() {
    status = "connecting";
    statusDetail = "";
    dropped = false;

    if (!term) return;
    term.reset();
    // Nothing comes from the server before login (which may wait for the
    // password dialog), so say what is happening instead of a blank screen.
    const target = `${server.user}@${server.host}${server.port !== 22 ? `:${server.port}` : ""}`;
    term.write(`\x1b[2m${t("term.connectingTo", { target })}\x1b[0m\r\n`);
    const gen = ++generation;

    let sid: string;
    try {
      // Passwörter/Passphrasen fragt der globale Dialog ab (siehe api.invoke).
      sid = await api.openSession(
        server.id,
        term.cols,
        term.rows,
        (bytes) => gen === generation && term?.write(bytes),
        (ev) => gen === generation && onClosed(ev),
      );
    } catch (e) {
      if (gen !== generation) return;
      status = "error";
      statusDetail = String(e);
      term?.write(`\x1b[31m${t("term.error", { detail: String(e) })}\x1b[0m\r\n`);
      return;
    }
    if (gen !== generation) {
      // Torn down while connecting.
      api.closeSession(sid).catch(() => {});
      return;
    }
    sessionId = sid;

    app.activeSessionId = sessionId;
    app.markUsed(server.id);
    status = "connected";

    onDataDisposable = term.onData((str) => {
      if (!sessionId) return;
      api.writeSession(sessionId, encode(encoder.encode(withCtrl(str)))).catch(() => {});
    });

    onResizeDisposable = term.onResize(({ cols, rows }) => {
      if (!sessionId) return;
      api.resizeSession(sessionId, cols, rows).catch(() => {});
    });

    // While connecting (incl. password prompt) the layout may have changed and
    // those resizes were not forwarded yet: re-measure, repaint, and tell the
    // PTY the real size so the remote shell draws into the visible area.
    await nextFrame();
    if (gen !== generation || !term) return;
    refit();
    api.resizeSession(sid, term.cols, term.rows).catch(() => {});
    term.focus();
  }

  function nextFrame(): Promise<void> {
    return new Promise((r) => requestAnimationFrame(() => r()));
  }

  /** Fit to the container and repaint. Skipped while the host is not laid out
   *  (0×0), otherwise xterm would shrink to a minimal grid. */
  function refit() {
    if (!term || !fit || !host) return;
    if (host.clientWidth === 0 || host.clientHeight === 0) return;
    fit.fit();
    term.refresh(0, term.rows - 1);
  }

  async function reconnect() {
    await teardownSession();
    await start();
  }

  async function disconnect() {
    await teardownSession();
    status = "closed";
    statusDetail = t("term.manual");
  }

  function resize() {
    refit();
  }

  /** Links öffnen im System-Browser, nie im App-Fenster. */
  function openLink(_ev: MouseEvent, uri: string) {
    if (!/^https?:\/\//i.test(uri)) return;
    openUrl(uri).catch((e) => toast.error(t("term.linkFailed", { detail: String(e) })));
  }

  onMount(async () => {
    term = new Terminal({
      fontFamily: "'JetBrains Mono', 'Menlo', monospace",
      fontSize: 13,
      theme: {
        background: "#0d1017",
        foreground: "#d1d5db",
        cursor: "#60a5fa",
      },
      cursorBlink: true,
      scrollback: 5000,
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new WebLinksAddon(openLink));
    // ⌘K (Strg+Shift+K) leert Bildschirm + Scrollback wie in Terminal.app/iTerm;
    // die aktuelle Prompt-Zeile bleibt stehen.
    term.attachCustomKeyEventHandler((e) => {
      if (!isAppShortcut(e, "k")) return true;
      if (e.type === "keydown") term?.clear();
      return false;
    });
    term.open(host);
    // Cell size is measured from the font: wait for it and for layout, or the
    // first fit (and the PTY size sent with openSession) is wrong.
    try {
      await document.fonts?.ready;
    } catch {}
    await nextFrame();
    refit();
    window.addEventListener("resize", resize);
    document.addEventListener("visibilitychange", onVisibility);
    resizeObserver = new ResizeObserver(() => refit());
    resizeObserver.observe(host);

    await start();
  });

  onDestroy(() => {
    window.removeEventListener("resize", resize);
    document.removeEventListener("visibilitychange", onVisibility);
    resizeObserver?.disconnect();
    resizeObserver = null;
    teardownSession();
    term?.dispose();
  });
</script>

<div class="container">
  <div class="header">
    <div class="title">
      <strong>{server.name}</strong>
      <span class="muted">{server.user}@{server.host}{server.port !== 22 ? `:${server.port}` : ""}</span>
    </div>
    <div class="actions">
      <button
        type="button"
        class="hbtn"
        onclick={reconnect}
        title={t("term.reconnect")}
        aria-label={t("term.reconnect")}
      >↻</button>
      <button
        type="button"
        class="hbtn"
        onclick={disconnect}
        disabled={status !== "connected" && status !== "connecting"}
        title={t("term.disconnect")}
        aria-label={t("term.disconnect")}
      >⏻</button>
      {#if canSplit && onSplit}
        <button
          type="button"
          class="hbtn"
          onclick={onSplit}
          title={t("term.split")}
          aria-label={t("term.newTerminal")}
        >＋</button>
      {/if}
      {#if canClose && onClose}
        <button
          type="button"
          class="hbtn close"
          onclick={onClose}
          title={t("term.closePane")}
          aria-label={t("term.closePaneAria")}
        >✕</button>
      {/if}
      <div
        class="status"
        class:ok={status === "connected"}
        class:bad={status === "error" || status === "closed"}
      >
        {t(`term.status.${status}` as MessageKey)}{statusDetail ? ` — ${statusDetail}` : ""}
      </div>
    </div>
  </div>

  <div class="term" bind:this={host}></div>

  {#if isIOS}
    <TerminalKeyBar
      {ctrl}
      onCtrl={() => (ctrl = !ctrl)}
      onKey={(data) => term?.input(data)}
      onArrow={sendArrow}
      onCopy={copyOutput}
      onPaste={pasteClipboard}
      onClear={() => term?.clear()}
    />
  {/if}

</div>

<style>
  .container {
    flex: 1;
    display: flex;
    flex-direction: column;
    position: relative;
    background: #0d1017;
    min-height: 0;
    min-width: 0;
    border: 1px solid #1f232b;
    border-radius: 4px;
    overflow: hidden;
  }
  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 6px 10px;
    background: #151923;
    border-bottom: 1px solid #2a2e37;
    color: #d1d5db;
    font-size: 13px;
    gap: 8px;
  }
  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted { color: #6b7280; margin-left: 8px; font-size: 12px; }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .hbtn {
    background: transparent;
    border: 1px solid #2a2e37;
    color: #9ca3af;
    width: 26px;
    height: 26px;
    border-radius: 5px;
    cursor: pointer;
    font-size: 13px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    line-height: 1;
    padding: 0;
  }
  .hbtn:hover:not(:disabled) {
    background: #1f232b;
    color: #e5e7eb;
    border-color: #3a3f4a;
  }
  .hbtn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .hbtn.close:hover { color: #f87171; border-color: #4a2222; }
  .status {
    font-size: 11px;
    color: #9ca3af;
    padding: 2px 8px;
    border-radius: 10px;
    background: #1f232b;
    margin-left: 4px;
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status.ok { color: #34d399; background: #052e26; }
  .status.bad { color: #f87171; background: #2d1212; }

  .term {
    flex: 1;
    padding: 4px;
    min-height: 0;
  }

</style>
