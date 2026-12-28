<script lang="ts">
  import { t } from "$lib/i18n/index.svelte";

  let {
    ctrl,
    onCtrl,
    onKey,
    onArrow,
    onCopy,
    onPaste,
    onClear,
  }: {
    ctrl: boolean;
    onCtrl: () => void;
    onKey: (data: string) => void;
    /** Final byte of the cursor sequence: A up, B down, C right, D left. */
    onArrow: (dir: "A" | "B" | "C" | "D") => void;
    onCopy: () => void;
    onPaste: () => void;
    onClear: () => void;
  } = $props();

  // Keeps the focus in the terminal, so the on-screen keyboard stays open.
  const keep = (e: Event) => e.preventDefault();
</script>

<div class="keys" role="toolbar" tabindex="-1" aria-label={t("term.keyBar")} onmousedown={keep}>
  <button type="button" class="clip" title={t("term.copyHint")} onclick={onCopy}>Copy</button>
  <button type="button" class="clip" onclick={onPaste}>Paste</button>
  <button type="button" class="clip" title={t("term.clearHint")} onclick={onClear}>Clear</button>
  <button type="button" onclick={() => onKey("\x1b")}>Esc</button>
  <button type="button" onclick={() => onKey("\t")}>Tab</button>
  <button type="button" class:on={ctrl} aria-pressed={ctrl} onclick={onCtrl}>Ctrl</button>
  <button type="button" class="arrow" aria-label="←" onclick={() => onArrow("D")}>←</button>
  <button type="button" class="arrow" aria-label="↑" onclick={() => onArrow("A")}>↑</button>
  <button type="button" class="arrow" aria-label="↓" onclick={() => onArrow("B")}>↓</button>
  <button type="button" class="arrow" aria-label="→" onclick={() => onArrow("C")}>→</button>
</div>

<style>
  .keys {
    display: flex;
    flex-shrink: 0;
    gap: 3px;
    padding: 5px 4px;
    background: #151923;
    border-top: 1px solid #2a2e37;
  }
  button {
    flex: 1 1 auto;
    min-width: 0;
    height: 40px;
    padding: 0 3px;
    background: #1f232b;
    border: 1px solid #2a2e37;
    border-radius: 6px;
    color: #d1d5db;
    font-size: 13px;
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }
  button.arrow { min-width: 28px; font-size: 15px; }
  @media (max-width: 360px) {
    .keys { gap: 2px; padding: 5px 2px; }
    button { padding: 0 1px; font-size: 11px; }
    button.arrow { min-width: 22px; }
  }
  button.clip { color: #93c5fd; }
  button:active { background: #3a3f4b; }
  button.on { background: #2563eb; border-color: #2563eb; color: #fff; }
</style>
