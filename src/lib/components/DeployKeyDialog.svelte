<script lang="ts">
  import { api } from "$lib/api";
  import { app } from "$lib/stores/app.svelte";
  import { errorText, isMsg, t, tm } from "$lib/i18n/index.svelte";
  import type { DeployReport, Server } from "$lib/types";

  let { server, onClose }: { server: Server; onClose: () => void } = $props();

  let password = $state("");
  // Re-running the deploy (e.g. after a failed key check, to harden now) must
  // reuse the key from the previous attempt instead of creating a new key with
  // the same name, which fails with "key file already exists".
  const baseKeyName = server.name.replace(/[^a-zA-Z0-9_-]/g, "_");
  const existingKey =
    (server.auth.mode === "key" &&
      app.keys.find((k) => server.auth.mode === "key" && k.id === server.auth.key_id)) ||
    app.keys.find((k) => k.name === baseKeyName || fileStem(k.private_path) === `terminalox_${baseKeyName}`);

  function fileStem(path: string): string {
    return path.split(/[\\/]/).pop() ?? "";
  }
  let keyChoice = $state<"new" | string>(existingKey ? existingKey.id : "new");
  let newKeyName = $state(uniqueKeyName(baseKeyName));

  function uniqueKeyName(base: string): string {
    const taken = new Set(
      app.keys.flatMap((k) => [k.name, fileStem(k.private_path).replace(/^terminalox_/, "")]),
    );
    if (!taken.has(base)) return base;
    let i = 2;
    while (taken.has(`${base}_${i}`)) i++;
    return `${base}_${i}`;
  }
  let assignToServer = $state(true);
  let sudoDiffers = $state(false);
  let sudoPassword = $state("");
  let submitting = $state(false);
  let error = $state<string | null>(null);
  let report = $state<DeployReport | null>(null);

  /** A file ~/.ssh/terminalox_<name> may exist without a key entry in the app
   *  (e.g. left over from a removed key). Never overwrite it: pick the next free name. */
  async function generateFreshKey(name: string) {
    for (let i = 1; i <= 20; i++) {
      const candidate = i === 1 ? name : `${name}_${i}`;
      try {
        return await app.generateKey(candidate);
      } catch (e) {
        if (isMsg(e) && e.code === "key_exists") continue;
        throw e;
      }
    }
    return app.generateKey(name);
  }

  async function submit(e: Event) {
    e.preventDefault();
    error = null;
    report = null;
    submitting = true;
    try {
      let keyId: string;
      if (keyChoice === "new") {
        keyId = (await generateFreshKey(newKeyName.trim())).id;
      } else {
        keyId = keyChoice;
      }
      const effectiveSudo = sudoDiffers && sudoPassword ? sudoPassword : null;
      report = await api.deployKey(
        server.id,
        keyId,
        password,
        assignToServer,
        effectiveSudo,
      );
      await app.refresh();
    } catch (e) {
      error = errorText(e);
    } finally {
      submitting = false;
    }
  }

  // The backend runs the steps in order and stops at the first one that fails,
  // so the first unchecked step failed and everything after it never ran.
  const steps = $derived(
    report
      ? [
          { ok: report.keyDeployed, label: t("step.keyDeployed") },
          { ok: report.keyAuthVerified, label: t("step.keyAuthVerified") },
          { ok: report.dropinInstalled, label: t("step.dropinInstalled") },
          { ok: report.sshdValidated, label: t("step.sshdValidated") },
          { ok: report.sshdReloaded, label: t("step.sshdReloaded") },
          { ok: report.passwordAuthConfirmedDisabled, label: t("step.passwordOff") },
        ]
      : [],
  );
  const firstFailed = $derived(steps.findIndex((s) => !s.ok));

  function stepState(i: number): "ok" | "failed" | "skipped" {
    if (steps[i].ok) return "ok";
    return i === firstFailed ? "failed" : "skipped";
  }

  const stepIcons = { ok: "✓", failed: "✗", skipped: "–" } as const;
</script>

<svelte:window
  onkeydown={(e) => e.key === "Escape" && !(submitting) && onClose()}
/>

<!-- Kein Schließen per Klick daneben: ein verirrter Klick würde alle Eingaben verwerfen. -->
<div class="overlay">
  <form class="dialog" onsubmit={submit}>
    {#if !report}
      <h3>{t("deploy.title", { name: server.name })}</h3>
      <p class="hint">{t("deploy.intro")}</p>

      <label>
        {t("deploy.chooseKey")}
        <select bind:value={keyChoice}>
          <option value="new">-- {t("deploy.newKey")} --</option>
          {#each app.keys as k (k.id)}
            <option value={k.id}>{k.name} ({k.algorithm})</option>
          {/each}
        </select>
      </label>

      {#if keyChoice === "new"}
        <label>
          {t("deploy.newKeyName")}
          <input bind:value={newKeyName} required />
        </label>
      {/if}

      <label>
        {t("deploy.password")}
        <input type="password" bind:value={password} required autofocus />
        <span class="hint">{t("deploy.passwordHint")}</span>
      </label>

      <label class="checkbox">
        <input type="checkbox" bind:checked={sudoDiffers} />
        {t("deploy.sudoDiffers")}
      </label>

      {#if sudoDiffers}
        <label>
          {t("deploy.sudoPassword")}
          <input type="password" bind:value={sudoPassword} />
        </label>
      {/if}

      <label class="checkbox">
        <input type="checkbox" bind:checked={assignToServer} />
        {t("deploy.assign")}
      </label>

      {#if error}<p class="error">{error}</p>{/if}

      <div class="buttons">
        <button type="button" onclick={onClose}>{t("common.cancel")}</button>
        <button type="submit" class="primary" disabled={submitting}>
          {submitting ? t("deploy.running") : t("deploy.submit")}
        </button>
      </div>
    {:else}
      <h3>
        {report.hardened ? `✓ ${t("deploy.hardened")}` : `⚠ ${t("deploy.partial")}`} —
        {server.name}
      </h3>

      <ul class="steps">
        {#each steps as step, i}
          {@const state = stepState(i)}
          <li class:ok={state === "ok"} class:failed={state === "failed"}>
            {stepIcons[state]} {step.label}
          </li>
        {/each}
      </ul>

      {#if report.warnings.length > 0}
        <div class="warnings">
          {#each report.warnings as w}
            <p class="warning">⚠ {tm(w)}</p>
          {/each}
        </div>
      {/if}

      {#if report.hardened}
        <p class="success">{t("deploy.successBody")}</p>
      {:else if report.keyAuthVerified}
        <p class="warning-box">{t("deploy.partialBody")}</p>
      {:else if report.keyDeployed}
        <p class="warning-box">{t("deploy.verifyFailedBody")}</p>
      {/if}

      <div class="buttons">
        <button type="button" class="primary" onclick={onClose}>OK</button>
      </div>
    {/if}
  </form>
</div>

<style>
  .overlay {
    position: fixed; inset: 0;
    background: rgba(0, 0, 0, 0.5);
    display: flex; align-items: center; justify-content: center;
    z-index: 50;
  }
  .dialog {
    background: #1f232b;
    color: #e5e7eb;
    border-radius: 10px;
    padding: 20px;
    width: 500px;
    box-shadow: 0 12px 40px rgba(0,0,0,0.5);
    border: 1px solid #2a2e37;
  }
  h3 { margin: 0 0 10px; font-size: 16px; }
  .hint { font-size: 13px; color: #9ca3af; margin: 0 0 14px; line-height: 1.5; }
  label { display: block; font-size: 12px; color: #9ca3af; margin-bottom: 10px; }
  label.checkbox { display: flex; align-items: center; gap: 8px; color: #e5e7eb; font-size: 13px; }
  label.checkbox input { width: auto; }
  input, select {
    width: 100%;
    padding: 8px 10px;
    background: #11141a;
    border: 1px solid #2a2e37;
    color: #e5e7eb;
    border-radius: 6px;
    margin-top: 4px;
    box-sizing: border-box;
    font-size: 14px;
  }
  code { background: #11141a; padding: 1px 5px; border-radius: 3px; font-size: 12px; }

  .steps {
    list-style: none;
    margin: 0 0 14px;
    padding: 0;
  }
  .steps li {
    padding: 6px 10px;
    border-radius: 4px;
    margin-bottom: 3px;
    color: #6b7280;
    background: #161a22;
    font-size: 13px;
  }
  .steps li.ok {
    color: #34d399;
    background: #052e26;
  }
  .steps li.failed {
    color: #f87171;
    background: #2d1416;
  }
  .warnings { margin: 10px 0; }
  .warning { color: #fbbf24; font-size: 12px; margin: 4px 0; line-height: 1.4; }
  .warning-box {
    background: #2d1f12;
    color: #fbbf24;
    padding: 10px;
    border-radius: 6px;
    font-size: 13px;
    line-height: 1.4;
  }
  .success {
    background: #052e26;
    color: #34d399;
    padding: 10px;
    border-radius: 6px;
    font-size: 13px;
    line-height: 1.4;
  }
  .error { color: #f87171; font-size: 13px; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
  button {
    padding: 8px 14px;
    border-radius: 6px;
    border: 1px solid #2a2e37;
    background: #2a2e37;
    color: #e5e7eb;
    cursor: pointer;
    font-size: 13px;
  }
  button.primary { background: #2563eb; border-color: #2563eb; }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
