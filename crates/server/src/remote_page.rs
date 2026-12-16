//! Standalone browser control page.
//!
//! This page is served only while a remote control path is enabled. It is
//! intentionally not a Dioxus view: it has to work on a phone without shipping
//! the desktop UI to the browser. The page uses the same colour and type tokens
//! as the app UI, inlined as CSS because it is a separate document.
//!
//! The operator types the control password into the page. It is kept in a
//! JavaScript variable for the life of the tab and is never written to a URL,
//! storage, or a request body. Signing uses a small SHA-256/HMAC implementation
//! rather than Web Crypto: `crypto.subtle` is undefined on the plain HTTP LAN
//! origin, while `crypto.getRandomValues` is available there.

/// Returns the remote control HTML document.
#[must_use]
pub(crate) fn html() -> &'static str {
    HTML
}

const HTML: &str = r####"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<title>Fruiterra match control</title>
<style>
  @font-face {
    font-family: "Archivo";
    src: url("assets/fonts/archivo-300.woff2") format("woff2");
    font-weight: 300;
    font-style: normal;
    font-display: swap;
  }
  @font-face {
    font-family: "Archivo";
    src: url("assets/fonts/archivo-400.woff2") format("woff2");
    font-weight: 400;
    font-style: normal;
    font-display: swap;
  }
  @font-face {
    font-family: "Archivo";
    src: url("assets/fonts/archivo-500.woff2") format("woff2");
    font-weight: 500;
    font-style: normal;
    font-display: swap;
  }
  @font-face {
    font-family: "Archivo";
    src: url("assets/fonts/archivo-600.woff2") format("woff2");
    font-weight: 600;
    font-style: normal;
    font-display: swap;
  }
  @font-face {
    font-family: "Archivo";
    src: url("assets/fonts/archivo-900.woff2") format("woff2");
    font-weight: 900;
    font-style: normal;
    font-display: swap;
  }
  :root {
    color-scheme: dark;
    --surface: #0b0d12;
    --raised: #11151d;
    --muted-surface: #151922;
    --line: #2a3140;
    --line-strong: #3a4356;
    --text: #eef2f8;
    --text-muted: #8d99ad;
    --text-faint: #6b7688;
    --accent: #ff7a1a;
    --accent-strong: #ff9346;
    --accent-soft: rgb(255 122 26 / 16%);
    --success: #3ecf8e;
    --warning: #f5b84b;
    --danger: #ef5b5b;
    --team-a: #2f6feb;
    --team-b: #df4450;
    --radius-sm: 4px;
    --radius-md: 6px;
    --radius-lg: 10px;
    --ease: cubic-bezier(0.22, 1, 0.36, 1);
    --font-display: "Archivo", "Segoe UI", system-ui, sans-serif;
    --font-mono: "Cascadia Mono", "Consolas", monospace;
    --shadow: 0 18px 40px rgb(0 0 0 / 32%);
  }
  * { box-sizing: border-box; }
  html, body { margin: 0; min-height: 100%; }
  body {
    background:
      radial-gradient(1100px 560px at 88% -12%, rgb(255 122 26 / 11%), transparent 62%),
      radial-gradient(820px 460px at -12% 0%, rgb(47 111 235 / 9%), transparent 58%),
      var(--surface);
    color: var(--text);
    font: 400 1rem/1.5 var(--font-display);
    -webkit-font-smoothing: antialiased;
  }
  body::before {
    content: "";
    position: fixed;
    inset: 0;
    pointer-events: none;
    background-image:
      linear-gradient(rgb(255 255 255 / 2.4%) 1px, transparent 1px),
      linear-gradient(90deg, rgb(255 255 255 / 2.4%) 1px, transparent 1px);
    background-size: 48px 48px;
    mask-image: radial-gradient(ellipse at 50% 0%, #000 0%, transparent 78%);
    opacity: 0.55;
  }
  .shell {
    position: relative;
    width: min(100%, 68rem);
    margin: 0 auto;
    padding: clamp(0.85rem, 2.4vw, 2rem);
    display: grid;
    gap: clamp(0.7rem, 1.5vw, 1.05rem);
  }
  .topbar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.85rem 1.25rem;
    align-items: center;
    justify-content: space-between;
    padding: 0.25rem 0 0.35rem;
  }
  .brand { display: flex; align-items: center; gap: 0.8rem; min-width: 0; }
  .brand-mark {
    flex: none;
    width: 0.55rem;
    height: 2.7rem;
    background: linear-gradient(180deg, var(--accent), var(--accent-strong));
    clip-path: polygon(34% 0, 100% 0, 66% 100%, 0 100%);
    box-shadow: 0 0 22px rgb(255 122 26 / 45%);
  }
  .brand-text { min-width: 0; }
  .eyebrow {
    margin: 0;
    color: var(--accent);
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.18em;
    text-transform: uppercase;
  }
  h1 {
    margin: 0.12rem 0 0;
    font-family: var(--font-display);
    font-size: clamp(1.5rem, 4.6vw, 2.3rem);
    font-weight: 900;
    line-height: 0.95;
    letter-spacing: 0.015em;
    text-transform: uppercase;
  }
  h2 {
    margin: 0.1rem 0 0;
    font-family: var(--font-display);
    font-size: clamp(1.1rem, 2.8vw, 1.45rem);
    font-weight: 900;
    line-height: 1;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.82rem;
    line-height: 1.45;
  }
  .connection {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.25rem;
    padding: 0.4rem 0.8rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: rgb(17 21 29 / 82%);
    color: var(--text-muted);
    font-size: 0.68rem;
    font-weight: 600;
    letter-spacing: 0.13em;
    text-transform: uppercase;
  }
  .connection-dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background: var(--warning);
    box-shadow: 0 0 0 3px rgb(245 184 75 / 15%);
  }
  .connection[data-state="online"] { color: var(--success); border-color: rgb(62 207 142 / 45%); }
  .connection[data-state="online"] .connection-dot {
    background: var(--success);
    box-shadow: 0 0 0 3px rgb(62 207 142 / 15%);
  }
  .connection[data-state="offline"] { color: var(--danger); border-color: rgb(239 91 91 / 45%); }
  .connection[data-state="offline"] .connection-dot {
    background: var(--danger);
    box-shadow: 0 0 0 3px rgb(239 91 91 / 15%);
  }
  .panel, .login-gate {
    background: linear-gradient(180deg, rgb(21 25 34 / 88%), rgb(11 13 18 / 94%));
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow);
  }
  .login-gate {
    display: grid;
    gap: 0.9rem;
    max-width: 32rem;
    margin: min(10vh, 5rem) auto 0;
    padding: 1.1rem;
  }
  .login-gate[hidden], .app-view[hidden] { display: none !important; }
  .login-head { display: grid; gap: 0.3rem; }
  .app-view { display: grid; gap: 1rem; }
  .topbar-actions { display: flex; align-items: center; gap: 0.65rem; margin-left: auto; }
  .help-tip { display: inline-flex; align-items: center; justify-content: center; color: var(--text-faint); cursor: help; vertical-align: middle; border-radius: 999px; outline: none; flex: 0 0 auto; }
  .help-tip:hover, .help-tip:focus-visible { color: var(--text-muted); }
  .help-tip svg { display: block; }
  .panel-head { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .unlock {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.55rem;
    align-items: end;
  }
  .field { display: grid; gap: 0.32rem; min-width: 0; }
  label {
    display: block;
    margin: 0 0 0.32rem;
    color: var(--text-muted);
    font-size: 0.65rem;
    font-weight: 600;
    letter-spacing: 0.11em;
    line-height: 1.25;
    text-transform: uppercase;
  }
  .field label { margin: 0; }
  input, select {
    width: 100%;
    min-width: 0;
    min-height: 44px;
    padding: 0.55rem 0.7rem;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    font: 500 0.9rem/1.3 var(--font-display);
    transition: border-color 120ms ease, background-color 120ms ease;
  }
  input::placeholder { color: var(--text-faint); }
  input[type="password"], input[type="text"], input[type="number"], input[type="datetime-local"] {
    font-family: var(--font-mono);
    font-size: 0.82rem;
  }
  input:focus, select:focus { border-color: var(--accent); }
  select option { background: var(--raised); color: var(--text); }
  button {
    min-height: 44px;
    padding: 0.58rem 0.9rem;
    color: var(--text);
    background: var(--muted-surface);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    font-family: var(--font-display);
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
  }
  button:hover:not(:disabled) {
    color: var(--accent-strong);
    background: rgb(255 122 26 / 8%);
    border-color: var(--accent);
  }
  button:active:not(:disabled) { transform: translateY(1px); }
  button:disabled { opacity: 0.42; cursor: not-allowed; }
  button.primary, #unlock {
    background: var(--accent);
    border-color: var(--accent);
    color: #140b04;
  }
  button.primary:hover:not(:disabled), #unlock:hover:not(:disabled) {
    background: var(--accent-strong);
    border-color: var(--accent-strong);
    color: #140b04;
  }
  button.ghost {
    background: transparent;
    border-color: var(--line);
    color: var(--text-muted);
  }
  button.ghost:hover:not(:disabled) { background: var(--muted-surface); color: var(--text); }
  button.team-a {
    border-color: rgb(47 111 235 / 55%);
    background: rgb(47 111 235 / 12%);
    color: #bcd0f7;
  }
  button.team-a:hover:not(:disabled) { background: var(--team-a); border-color: var(--team-a); color: #fff; }
  button.team-b {
    border-color: rgb(223 68 80 / 55%);
    background: rgb(223 68 80 / 12%);
    color: #f7c3c7;
  }
  button.team-b:hover:not(:disabled) { background: var(--team-b); border-color: var(--team-b); color: #fff; }
  button.undo {
    border-color: rgb(245 184 75 / 55%);
    color: var(--warning);
    background: rgb(245 184 75 / 8%);
  }
  button.undo:hover:not(:disabled) { background: var(--warning); border-color: var(--warning); color: #1a1205; }
  :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .status, .alert {
    margin: 0;
    padding: 0.55rem 0.75rem;
    border-radius: var(--radius-sm);
    font-size: 0.78rem;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .status {
    background: rgb(17 21 29 / 72%);
    border: 1px solid var(--line);
    color: var(--text-muted);
  }
  .status[data-tone="success"] {
    color: var(--success);
    border-color: rgb(62 207 142 / 50%);
    background: rgb(62 207 142 / 8%);
  }
  .alert {
    padding: 0.65rem 0.8rem;
    border: 1px solid var(--danger);
    background: rgb(239 91 91 / 12%);
    color: #ffc7c7;
  }
  .session { display: flex; flex-wrap: wrap; gap: 0.55rem; align-items: center; min-width: 0; }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr));
    gap: 0.5rem;
    min-width: 0;
  }
  .grid button { width: 100%; }
  .tabs {
    position: sticky;
    top: 0.4rem;
    z-index: 20;
    display: flex;
    gap: 0.3rem;
    padding: 0.3rem;
    overflow-x: auto;
    background: rgb(9 11 16 / 88%);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    backdrop-filter: blur(10px);
    scrollbar-width: thin;
  }
  .tabs .tab {
    flex: 0 0 auto;
    min-height: 40px;
    padding: 0.45rem 0.8rem;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-muted);
    font-size: 0.7rem;
    letter-spacing: 0.12em;
  }
  .tabs .tab:hover:not(:disabled) {
    color: var(--text);
    background: rgb(255 255 255 / 5%);
    border-color: transparent;
  }
  .tabs .tab[aria-selected="true"] {
    color: #140b04;
    background: var(--accent);
    border-color: var(--accent);
    box-shadow: 0 0 18px rgb(255 122 26 / 32%);
  }
  .tabs .tab[aria-selected="true"]:hover { color: #140b04; background: var(--accent-strong); }
  .match-toolbar { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
  .match-toolbar .status { flex: 1 1 16rem; }
  .panel {
    display: grid;
    gap: 0.85rem;
    padding: clamp(0.85rem, 2vw, 1.15rem);
    border-top: 3px solid var(--accent);
    min-width: 0;
  }
  .panel-head {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1rem;
    align-items: baseline;
    justify-content: space-between;
  }
  .sets { display: grid; gap: 0.55rem; min-width: 0; }
  .set {
    min-width: 0;
    background: rgb(11 13 18 / 55%);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }
  .set > summary {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-height: 44px;
    padding: 0.5rem 0.8rem;
    color: var(--text);
    font-size: 0.76rem;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    cursor: pointer;
    list-style: none;
  }
  .set > summary::-webkit-details-marker { display: none; }
  .set > summary::after {
    content: "";
    flex: none;
    width: 0.42rem;
    height: 0.42rem;
    margin-left: 0.15rem;
    border-right: 2px solid var(--text-muted);
    border-bottom: 2px solid var(--text-muted);
    transform: rotate(45deg);
    transition: transform 160ms var(--ease), border-color 160ms var(--ease);
  }
  .set[open] > summary {
    color: var(--accent-strong);
    border-bottom: 1px solid var(--line);
  }
  .set[open] > summary::after {
    transform: rotate(-135deg);
    border-color: var(--accent);
  }
  .set-note {
    margin-left: auto;
    color: var(--text-faint);
    font-size: 0.62rem;
    font-weight: 500;
    letter-spacing: 0.12em;
  }
  .set-body { display: grid; gap: 0.7rem; padding: 0.8rem; min-width: 0; }
  .match-row { display: grid; gap: 0.55rem; align-items: end; min-width: 0; }
  .match-row > * { min-width: 0; }
  .match-row > div { display: grid; gap: 0.32rem; }
  .scene-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: 0.5rem;
  }
  .scene-button {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-height: 52px;
    padding: 0.65rem 0.8rem;
    text-align: left;
    letter-spacing: 0.08em;
  }
  .scene-button[aria-pressed="true"] {
    color: #140b04;
    background: var(--accent);
    border-color: var(--accent);
    box-shadow: 0 0 18px rgb(255 122 26 / 32%);
  }
  .scene-button[aria-pressed="true"]:hover:not(:disabled) {
    color: #140b04;
    background: var(--accent-strong);
    border-color: var(--accent-strong);
  }
  .scene-button .dot {
    flex: none;
    width: 0.45rem;
    height: 0.45rem;
    border-radius: 50%;
    background: var(--line-strong);
  }
  .scene-button[aria-pressed="true"] .dot { background: #140b04; }
  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    min-height: 44px;
    padding: 0.35rem 0.55rem;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: rgb(11 13 18 / 55%);
  }
  .switch-row .switch-copy { min-width: 0; }
  .switch-row strong {
    display: block;
    font-size: 0.74rem;
    font-weight: 600;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }
  .switch-row small { color: var(--text-faint); font-size: 0.68rem; }
  .switch {
    position: relative;
    flex: none;
    width: 46px;
    height: 26px;
    min-height: 26px;
    padding: 0;
    border-radius: 999px;
    background: var(--line);
    border: 1px solid var(--line-strong);
  }
  .switch::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--text-muted);
    transition: transform 160ms var(--ease), background-color 160ms var(--ease);
  }
  .switch[aria-checked="true"] { background: rgb(255 122 26 / 25%); border-color: var(--accent); }
  .switch[aria-checked="true"]::after { transform: translateX(20px); background: var(--accent); }
  .map-tools { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
  .map-tools .status { flex: 1 1 14rem; }
  .map-list { display: grid; gap: 0.65rem; }
  .map-card {
    display: grid;
    gap: 0.7rem;
    padding: 0.85rem;
    background: linear-gradient(180deg, rgb(21 25 34 / 90%), rgb(11 13 18 / 92%));
    border: 1px solid var(--line);
    border-left: 3px solid var(--line-strong);
    border-radius: var(--radius-sm);
  }
  .map-card[data-current="true"] { border-left-color: var(--accent); }
  .map-card[data-complete="true"] { border-left-color: var(--success); }
  .map-head {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 0.75rem;
    align-items: baseline;
    justify-content: space-between;
  }
  .map-title {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 900;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .map-badges { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .badge {
    padding: 0.15rem 0.4rem;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-faint);
    font-size: 0.6rem;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .badge[data-on="true"] { color: var(--accent); border-color: rgb(255 122 26 / 50%); }
  .map-fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
    gap: 0.55rem;
  }
  .map-scores {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    gap: 0.45rem;
    align-items: end;
  }
  .map-scores .vs {
    padding-bottom: 0.7rem;
    color: var(--text-faint);
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.12em;
  }
  .map-actions { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  .map-actions button { flex: 1 1 7rem; min-height: 40px; font-size: 0.68rem; }
  .bans {
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: rgb(9 11 16 / 45%);
  }
  .bans > summary {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 42px;
    padding: 0.45rem 0.7rem;
    color: var(--text-muted);
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.11em;
    text-transform: uppercase;
    cursor: pointer;
    list-style: none;
  }
  .bans > summary::-webkit-details-marker { display: none; }
  .bans > summary::after { content: "+"; margin-left: auto; color: var(--accent); font-size: 0.9rem; }
  .bans[open] > summary::after { content: "−"; }
  .bans-body { display: grid; gap: 0.55rem; padding: 0.7rem; }
  .confirm-panel {
    position: sticky;
    bottom: 0.75rem;
    z-index: 20;
    display: grid;
    gap: 0.6rem;
    min-width: 0;
    padding: 0.85rem 1rem;
    border: 1px solid var(--accent);
    border-left-width: 3px;
    border-radius: var(--radius-sm);
    background: linear-gradient(90deg, rgb(255 122 26 / 22%), rgb(21 25 34 / 97%));
    box-shadow: var(--shadow);
    backdrop-filter: blur(8px);
  }
  .confirm-panel .session { justify-content: flex-start; }
  .confirm-panel .hint { color: var(--accent-strong); font-weight: 600; letter-spacing: 0.1em; text-transform: uppercase; }
  .empty { margin: 0; padding: 0.85rem; border: 1px dashed var(--line); border-radius: var(--radius-sm); color: var(--text-faint); font-size: 0.78rem; text-align: center; }
  [hidden] { display: none !important; }
  @media (min-width: 38rem) {
    .match-row { grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr)); }
  }
  @media (max-width: 37.99rem) {
    .unlock { grid-template-columns: minmax(0, 1fr); }
    .map-scores { grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); }
  }
  @media (prefers-reduced-motion: reduce) {
    *, *::before, *::after {
      transition: none !important;
      animation: none !important;
      scroll-behavior: auto !important;
    }
  }
</style>
</head>
<body>
<main class="shell">
  <header class="topbar">
    <div class="brand">
      <span class="brand-mark" aria-hidden="true"></span>
      <div class="brand-text">
        <p class="eyebrow">Fruiterra Graphics Controller</p>
        <h1>Match control</h1>
      </div>
    </div>
    <div class="topbar-actions">
      <div class="connection" id="connection" data-state="checking">
        <span class="connection-dot" aria-hidden="true"></span>
        <span id="connection-label">Checking</span>
      </div>
      <button type="button" class="ghost" id="disconnect" hidden>Disconnect</button>
    </div>
  </header>

  <section class="login-gate" id="login-gate" aria-labelledby="login-title">
    <div class="login-head">
      <p class="eyebrow" id="login-title">Remote access</p>
      <h2>Enter control password</h2>
      <p class="hint">Use the control password from Settings → Local control. <span class="help-tip" tabindex="0" title="This password is saved on this device after unlock until you disconnect."><svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" focusable="false"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.2 6.1a1.9 1.9 0 1 1 3.2 1.35c-.62.58-.9.86-.9 1.55" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/><circle cx="8" cy="11.1" r="0.55" fill="currentColor"/></svg></span></p>
    </div>
    <form id="unlock-form" class="unlock">
      <div class="field">
        <label for="token">Control password</label>
        <input id="token" name="token" type="password" autocomplete="off" spellcheck="false" required>
      </div>
      <button type="submit" id="unlock" class="primary">Unlock controls</button>
    </form>
  </section>

  <div class="app-view" id="app-view" hidden>
  <p class="alert" id="alert" role="alert" hidden></p>

  <nav class="tabs" id="tabs" role="tablist" aria-label="Control sections">
    <button type="button" class="tab" id="tab-scenes" role="tab" aria-selected="true" aria-controls="panel-scenes" tabindex="0">Scenes</button>
    <button type="button" class="tab" id="tab-match" role="tab" aria-selected="false" aria-controls="panel-match" tabindex="-1">Match</button>
    <button type="button" class="tab" id="tab-score" role="tab" aria-selected="false" aria-controls="panel-score" tabindex="-1">Score</button>
    <button type="button" class="tab" id="tab-maps" role="tab" aria-selected="false" aria-controls="panel-maps" tabindex="-1">Maps</button>
  </nav>

  <div class="match-toolbar">
    <p class="status" id="status" role="status" aria-live="polite" aria-busy="true">Checking connection…</p>
    <button type="button" class="undo" id="undo" hidden>Undo last change</button>
  </div>

  <div class="panels" id="match-controls" aria-busy="false">
    <section class="panel" id="panel-scenes" role="tabpanel" aria-labelledby="tab-scenes">
      <div class="panel-head">
        <h2>Scenes</h2>
        <span class="help-tip" tabindex="0" title="Show or hide overlays. Changes apply immediately."><svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" focusable="false"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.2 6.1a1.9 1.9 0 1 1 3.2 1.35c-.62.58-.9.86-.9 1.55" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/><circle cx="8" cy="11.1" r="0.55" fill="currentColor"/></svg></span>
      </div>
      <div class="scene-grid" id="scene-buttons">
        <p class="empty">Loading scenes…</p>
      </div>
    </section>

    <section class="panel" id="panel-match" role="tabpanel" aria-labelledby="tab-match" hidden>
      <div class="panel-head">
        <h2>Match setup</h2>
        <span class="help-tip" tabindex="0" title="Match identity, teams, and format. Save buttons apply each group."><svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" focusable="false"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.2 6.1a1.9 1.9 0 1 1 3.2 1.35c-.62.58-.9.86-.9 1.55" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/><circle cx="8" cy="11.1" r="0.55" fill="currentColor"/></svg></span>
      </div>
      <div class="sets">
        <details class="set" open>
          <summary><span>Identity</span></summary>
          <div class="set-body">
            <div class="match-row">
              <div><label for="title-input">Title</label><input id="title-input" type="text" maxlength="120" data-action="set_match_title" data-fields="value:#title-input"></div>
              <div><label for="subtitle-input">Subtitle</label><input id="subtitle-input" type="text" maxlength="120" data-action="set_match_subtitle" data-fields="value:#subtitle-input"></div>
            </div>
            <div class="match-row">
              <div><label for="scheduled-input">Scheduled start</label><input id="scheduled-input" type="datetime-local" data-action="set_match_scheduled_at" data-fields="value:#scheduled-input"></div>
              <div><label for="first-to">Format</label><select id="first-to" data-action="set_match_first_to" data-fields="score:#first-to|int"><option value="1">First to 1</option><option value="2">First to 2</option><option value="3">First to 3</option><option value="4">First to 4</option></select></div>
            </div>
            <div class="match-row">
              <div><label for="match-status-select">Status</label><select id="match-status-select" data-action="set_match_status" data-fields="status:#match-status-select"><option value="pre">Upcoming</option><option value="live">Live</option><option value="post">Complete</option></select></div>
              <div><label for="side-select">Side indicator</label><select id="side-select" data-action="set_match_side" data-fields="side:#side-select"><option value="neutral">Neutral</option><option value="home_attacks">Attack / Defend</option><option value="home_defends">Defend / Attack</option></select></div>
            </div>
          </div>
        </details>

        <details class="set" open>
          <summary><span>Teams</span></summary>
          <div class="set-body">
            <div class="match-row">
              <div><label for="team-a">Team A</label><select id="team-a" data-action="set_match_team" data-fields="team:a,value:#team-a"><option value="">Select team</option></select></div>
              <div><label for="team-b">Team B</label><select id="team-b" data-action="set_match_team" data-fields="team:b,value:#team-b"><option value="">Select team</option></select></div>
            </div>
            <div class="match-row">
              <div><label for="record-a">Team A record</label><input id="record-a" type="text" maxlength="24" data-action="set_match_record" data-fields="team:a,value:#record-a"></div>
              <div><label for="record-b">Team B record</label><input id="record-b" type="text" maxlength="24" data-action="set_match_record" data-fields="team:b,value:#record-b"></div>
            </div>
            <div class="switch-row">
              <div class="switch-copy">
                <strong>Swap sides</strong>
                <small>Flip the teams on the overlay.</small>
              </div>
              <button type="button" class="switch" id="swap-sides" role="switch" aria-checked="false" aria-label="Swap sides" data-action="set_swap_sides" data-fields="enabled:#swap-sides|bool"></button>
            </div>
          </div>
        </details>
      </div>
    </section>

    <section class="panel" id="panel-score" role="tabpanel" aria-labelledby="tab-score" hidden>
      <div class="panel-head">
        <h2>Score</h2>
      </div>
      <div class="sets">
        <details class="set" open>
          <summary><span>Scoring mode</span><span class="set-note" id="scoring-mode">Derived</span></summary>
          <div class="set-body">
            <div class="switch-row">
              <div class="switch-copy">
                <strong>Manual score override</strong>
                <small>When off, the series score follows completed maps.</small>
              </div>
              <button type="button" class="switch" id="manual-scoring" role="switch" aria-checked="false" aria-label="Manual score override" data-action="set_manual_scoring" data-fields="enabled:#manual-scoring|bool"></button>
            </div>
            <div class="match-row" id="manual-fields" hidden>
              <div><label for="manual-a">Team A score</label><input id="manual-a" type="number" min="0" max="999" value="0" data-action="set_manual_score" data-fields="team:a,score:#manual-a|int"></div>
              <div><label for="manual-b">Team B score</label><input id="manual-b" type="number" min="0" max="999" value="0" data-action="set_manual_score" data-fields="team:b,score:#manual-b|int"></div>
            </div>
          </div>
        </details>
        <details class="set" id="quick-adjust" open>
          <summary><span>Quick adjust</span></summary>
          <div class="set-body">
            <div class="grid">
              <button type="button" class="team-a" data-action="score_adjust" data-fields="team:a,delta:-1|int">A −1</button>
              <button type="button" class="team-a" data-action="score_adjust" data-fields="team:a,delta:1|int">A +1</button>
              <button type="button" class="team-b" data-action="score_adjust" data-fields="team:b,delta:-1|int">B −1</button>
              <button type="button" class="team-b" data-action="score_adjust" data-fields="team:b,delta:1|int">B +1</button>
            </div>
          </div>
        </details>
      </div>
    </section>

    <section class="panel" id="panel-maps" role="tabpanel" aria-labelledby="tab-maps" hidden>
      <div class="panel-head">
        <h2>Maps & bans</h2>
      </div>
      <div class="map-tools">
        <button type="button" id="add-map">Add map</button>
        <button type="button" data-action="reset_maps" data-confirm="Reset every map slot?">Reset maps</button>
        <button type="button" id="reset-bans" data-action="reset_hero_bans" data-confirm="Clear every hero ban?" hidden>Reset bans</button>
      </div>
      <div class="map-list" id="map-list">
        <p class="empty">Loading maps…</p>
      </div>
    </section>
  </div>

  <div class="confirm-panel" id="confirm-panel" role="dialog" aria-labelledby="confirm-heading" hidden>
    <p class="hint" id="confirm-heading">Confirm change</p>
    <p class="status" id="confirm-detail"></p>
    <div class="session">
      <button type="button" class="primary" id="confirm-apply">Confirm</button>
      <button type="button" class="ghost" id="confirm-cancel">Cancel</button>
    </div>
  </div>
</main>

<script>
(() => {
  "use strict";

  const K = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
  ];
  const INITIAL = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19
  ];
  const encoder = new TextEncoder();
  const ror = (x, n) => (x >>> n) | (x << (32 - n));

  function sha256(bytes) {
    const h = INITIAL.slice();
    const bitLength = bytes.length * 8;
    const paddedLength = bytes.length + 1 + ((56 - ((bytes.length + 1) % 64) + 64) % 64) + 8;
    const message = new Uint8Array(paddedLength);
    message.set(bytes);
    message[bytes.length] = 0x80;
    const view = new DataView(message.buffer);
    view.setUint32(paddedLength - 8, Math.floor(bitLength / 0x100000000), false);
    view.setUint32(paddedLength - 4, bitLength >>> 0, false);

    const w = new Uint32Array(64);
    for (let offset = 0; offset < paddedLength; offset += 64) {
      for (let i = 0; i < 16; i++) w[i] = view.getUint32(offset + i * 4, false);
      for (let i = 16; i < 64; i++) {
        const x = w[i - 15];
        const y = w[i - 2];
        const s0 = ror(x, 7) ^ ror(x, 18) ^ (x >>> 3);
        const s1 = ror(y, 17) ^ ror(y, 19) ^ (y >>> 10);
        w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
      }
      let [a, b, c, d, e, f, g, old] = h;
      for (let i = 0; i < 64; i++) {
        const big1 = ror(e, 6) ^ ror(e, 11) ^ ror(e, 25);
        const choose = (e & f) ^ (~e & g);
        const t1 = (old + big1 + choose + K[i] + w[i]) >>> 0;
        const big0 = ror(a, 2) ^ ror(a, 13) ^ ror(a, 22);
        const majority = (a & b) ^ (a & c) ^ (b & c);
        const t2 = (big0 + majority) >>> 0;
        old = g; g = f; f = e; e = (d + t1) >>> 0;
        d = c; c = b; b = a; a = (t1 + t2) >>> 0;
      }
      h[0] = (h[0] + a) >>> 0; h[1] = (h[1] + b) >>> 0;
      h[2] = (h[2] + c) >>> 0; h[3] = (h[3] + d) >>> 0;
      h[4] = (h[4] + e) >>> 0; h[5] = (h[5] + f) >>> 0;
      h[6] = (h[6] + g) >>> 0; h[7] = (h[7] + old) >>> 0;
    }
    const out = new Uint8Array(32);
    const outView = new DataView(out.buffer);
    for (let i = 0; i < 8; i++) outView.setUint32(i * 4, h[i], false);
    return out;
  }

  function hmacSha256(key, message) {
    let block = key;
    if (block.length > 64) block = sha256(block);
    const innerKey = new Uint8Array(64);
    innerKey.set(block);
    const ipad = new Uint8Array(64);
    const opad = new Uint8Array(64);
    for (let i = 0; i < 64; i++) {
      ipad[i] = innerKey[i] ^ 0x36;
      opad[i] = innerKey[i] ^ 0x5c;
    }
    const inner = new Uint8Array(64 + message.length);
    inner.set(ipad);
    inner.set(message, 64);
    const innerHash = sha256(inner);
    const outer = new Uint8Array(96);
    outer.set(opad);
    outer.set(innerHash, 64);
    return sha256(outer);
  }

  const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  const randomNonce = () => {
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    return "n" + hex(bytes);
  };
  const escapeHtml = (value) => String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");

  const status = document.getElementById("status");
  const alertBox = document.getElementById("alert");
  const unlockForm = document.getElementById("unlock-form");
  const tokenInput = document.getElementById("token");
  const loginGate = document.getElementById("login-gate");
  const appView = document.getElementById("app-view");
  const disconnect = document.getElementById("disconnect");
  const matchControls = document.getElementById("match-controls");
  const confirmPanel = document.getElementById("confirm-panel");
  const confirmDetail = document.getElementById("confirm-detail");
  const confirmApply = document.getElementById("confirm-apply");
  const confirmCancel = document.getElementById("confirm-cancel");
  const undoButton = document.getElementById("undo");
  const connection = document.getElementById("connection");
  const connectionLabel = document.getElementById("connection-label");
  const tablist = document.getElementById("tabs");
  const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
  const panels = tabs.map((tab) => document.getElementById(tab.getAttribute("aria-controls")));
  const sceneButtons = document.getElementById("scene-buttons");
  const mapList = document.getElementById("map-list");
  const resetBans = document.getElementById("reset-bans");
  const manualFields = document.getElementById("manual-fields");
  const quickAdjust = document.getElementById("quick-adjust");
  const scoringMode = document.getElementById("scoring-mode");
  const teamA = document.getElementById("team-a");
  const teamB = document.getElementById("team-b");
  const swapSides = document.getElementById("swap-sides");
  const manualScoring = document.getElementById("manual-scoring");

  let token = null;
  let online = false;
  let pending = false;
  let lastUndo = null;
  let prepared = null;
  let snapshot = null;

  const ACTION_LABEL = {
    set_scene: "Scene",
    set_match_title: "Title",
    set_match_subtitle: "Subtitle",
    set_match_scheduled_at: "Scheduled start",
    set_match_first_to: "Format",
    set_match_status: "Status",
    set_match_side: "Side indicator",
    set_match_team: "Team",
    set_match_record: "Team record",
    set_swap_sides: "Swap sides",
    set_manual_scoring: "Scoring mode",
    set_manual_score: "Score",
    score_adjust: "Score",
    reset_maps: "Reset maps",
    reset_hero_bans: "Reset bans",
    insert_map: "Add map",
    remove_map: "Remove map",
    move_map: "Move map",
    set_map_completed: "Map complete",
    set_current_map: "Current map",
    clear_current_map: "Current map",
    set_map_scores: "Map scores",
    set_first_ban_team: "First ban",
    set_hero_ban: "Hero ban",
    set_map_name: "Map name",
    set_map_mode: "Game mode",
    set_map_pick: "Chosen by",
    undo: "Undo"
  };

  const ERROR_TEXT = {
    unauthorised: "The password was not accepted. Check it in Settings → Local control.",
    loopback_only: "Remote control is not enabled on the controller.",
    stale_timestamp: "The request was too old. Check the controller's clock and try again.",
    invalid_nonce: "The request could not be identified. Try the button again.",
    replayed_nonce: "That press was already used. Try the button again.",
    rate_limited: "Too many presses at once. Wait a moment and try again.",
    control_unavailable: "The controller is not ready. Start the overlay server and try again.",
    invalid_request: "The controller could not read that request. Try the button again.",
    confirmation_required: "Confirm this change before sending it again.",
    undo_unavailable: "That undo action has expired or was already used."
  };

  function selectTab(tab, focus) {
    for (let i = 0; i < tabs.length; i++) {
      const selected = tabs[i] === tab;
      tabs[i].setAttribute("aria-selected", selected ? "true" : "false");
      tabs[i].tabIndex = selected ? 0 : -1;
      panels[i].hidden = !selected;
    }
    if (focus) {
      tab.focus({ preventScroll: true });
    }
  }

  function setSession(active) {
    const on = !!active && !!token;
    loginGate.hidden = on;
    appView.hidden = !on;
    disconnect.hidden = !on;
    if (!on) tokenInput.focus({ preventScroll: true });
  }

  function setConnection(state) {
    connection.dataset.state = state;
    connectionLabel.textContent = state === "online" ? "Online" : state === "offline" ? "Offline" : "Checking";
  }

  function say(message, tone) {
    status.textContent = message;
    status.setAttribute("aria-busy", "false");
    if (tone === "success") status.dataset.tone = "success";
    else delete status.dataset.tone;
  }

  function warn(message) {
    alertBox.textContent = message;
    alertBox.hidden = false;
  }

  function clearAlert() {
    alertBox.textContent = "";
    alertBox.hidden = true;
  }

  function syncButtons(keepMessage = false) {
    const disabled = !token || !online || pending;
    for (const control of matchControls.querySelectorAll("button, input, select, textarea")) {
      if (control.closest("#unlock-form")) continue;
      control.disabled = disabled || control.dataset.alwaysDisabled === "true";
    }
    confirmApply.disabled = disabled;
    undoButton.hidden = !lastUndo;
    undoButton.disabled = disabled || !lastUndo;
    matchControls.setAttribute("aria-busy", pending ? "true" : "false");
    if (!pending && !keepMessage) {
      if (!online) {
        say("Cannot reach the controller.");
      } else if (!token) {
        say("Enter the control password to unlock.");
      } else {
        say("Ready.");
      }
    }
  }

  async function checkConnection() {
    setConnection("checking");
    try {
      const response = await fetch("health", { cache: "no-store" });
      online = response.ok;
    } catch {
      online = false;
    }
    setConnection(online ? "online" : "offline");
    syncButtons();
    if (!online) warn("The overlay server is not answering.");
    else clearAlert();
  }

  function collectFields(spec) {
    const result = {};
    if (!spec) return result;
    for (const entry of spec.split(",")) {
      const [assignment, kind] = entry.split("|");
      const separator = assignment.indexOf(":");
      const name = assignment.slice(0, separator);
      const source = assignment.slice(separator + 1);
      const element = source.startsWith("#") ? document.querySelector(source) : null;
      const raw = element ? element.value : source;
      result[name] = kind === "int"
        ? Number(raw)
        : kind === "bool"
          ? (element && element.type === "checkbox"
            ? element.checked
            : element && element.getAttribute("role") === "switch"
              ? element.getAttribute("aria-checked") === "true"
              : raw === "true")
          : raw;
    }
    return result;
  }

  function prepare(button, action, fields) {
    prepared = { button, action, fields };
    confirmDetail.textContent = button.dataset.confirm;
    confirmPanel.hidden = false;
    syncButtons(true);
    confirmApply.focus({ preventScroll: true });
  }

  function closeConfirm(returnFocus) {
    const button = prepared && prepared.button;
    const focusId = button ? button.id : "";
    prepared = null;
    confirmPanel.hidden = true;
    confirmDetail.textContent = "";
    if (returnFocus) {
      syncButtons();
      refreshData(true).finally(() => {
        const target = focusId ? document.getElementById(focusId) : null;
        if (target && !target.disabled) target.focus({ preventScroll: true });
      });
    } else {
      syncButtons(true);
    }
  }

  async function refreshData(force) {
    if (pending) return;
    if (!force && document.activeElement && matchControls.contains(document.activeElement) &&
        /^(INPUT|SELECT|TEXTAREA)$/.test(document.activeElement.tagName)) {
      return;
    }
    try {
      const response = await fetch("remote/data", { cache: "no-store" });
      if (response.status === 204) {
        snapshot = null;
      } else if (response.ok) {
        snapshot = await response.json();
      } else {
        snapshot = null;
      }
    } catch {
      snapshot = null;
    }
    render();
  }

  function render() {
    const active = document.activeElement && document.activeElement.id;
    if (!snapshot) {
      sceneButtons.innerHTML = '<p class="empty">No control data yet.</p>';
      mapList.innerHTML = '<p class="empty">No match loaded.</p>';
      resetBans.hidden = true;
      if (active) {
        const again = document.getElementById(active);
        if (again && !again.disabled) again.focus();
      }
      return;
    }

    renderScenes();
    renderMatch();
    renderScore();
    renderMaps();
    if (active) {
      const again = document.getElementById(active);
      if (again && !again.disabled) again.focus();
    }
    syncButtons(true);
  }

  function renderScenes() {
    const included = new Set(snapshot.includedScenes || []);
    const scenes = snapshot.scenes.filter((scene) => included.has(scene.file));
    if (!scenes.length) {
      sceneButtons.innerHTML = '<p class="empty">No auto-overlay scenes are included in the app.</p>';
      return;
    }
    sceneButtons.innerHTML = scenes.map((scene) => {
      const active = scene.file === snapshot.activeScene;
      return '<button type="button" class="scene-button" data-action="set_scene" data-scene="' +
        escapeHtml(scene.file) + '" aria-pressed="' + (active ? "true" : "false") + '">' +
        '<span>' + escapeHtml(scene.label) + '</span><span class="dot" aria-hidden="true"></span></button>';
    }).join("");
  }

  function fillTeamSelect(select, teams, selected) {
    const options = ['<option value="">Select team</option>'];
    for (const team of teams) {
      const label = [team.tag, team.name].filter(Boolean).join(" — ") || team.id;
      options.push('<option value="' + escapeHtml(team.id) + '"' + (team.id === selected ? " selected" : "") + ">" + escapeHtml(label) + "</option>");
    }
    select.innerHTML = options.join("");
  }

  function renderMatch() {
    const match = snapshot.match;
    if (!match) return;
    if (document.activeElement !== document.getElementById("title-input")) document.getElementById("title-input").value = match.title || "";
    if (document.activeElement !== document.getElementById("subtitle-input")) document.getElementById("subtitle-input").value = match.subtitle || "";
    if (document.activeElement !== document.getElementById("scheduled-input")) document.getElementById("scheduled-input").value = match.scheduledAt || "";
    document.getElementById("first-to").value = String(match.firstTo);
    document.getElementById("match-status-select").value = match.status;
    document.getElementById("side-select").value = ["neutral", "home_attacks", "home_defends"][match.side] || "neutral";
    if (document.activeElement !== teamA) fillTeamSelect(teamA, snapshot.teams, match.teamA);
    if (document.activeElement !== teamB) fillTeamSelect(teamB, snapshot.teams, match.teamB);
    if (document.activeElement !== document.getElementById("record-a")) document.getElementById("record-a").value = match.teamARecord || "";
    if (document.activeElement !== document.getElementById("record-b")) document.getElementById("record-b").value = match.teamBRecord || "";
    swapSides.setAttribute("aria-checked", match.swapSides ? "true" : "false");
  }

  function renderScore() {
    const match = snapshot.match;
    if (!match) return;
    manualScoring.setAttribute("aria-checked", match.manualScoring ? "true" : "false");
    manualFields.hidden = !match.manualScoring;
    quickAdjust.hidden = !match.manualScoring;
    scoringMode.textContent = match.manualScoring ? "Manual" : "Derived";
    if (document.activeElement !== document.getElementById("manual-a")) document.getElementById("manual-a").value = String(match.scoreA);
    if (document.activeElement !== document.getElementById("manual-b")) document.getElementById("manual-b").value = String(match.scoreB);
  }

  function optionList(values, selected) {
    return values.map((value) => '<option value="' + escapeHtml(value) + '"' +
      (value === selected ? " selected" : "") + ">" + escapeHtml(value) + "</option>").join("");
  }

  function renderMaps() {
    const match = snapshot.match;
    if (!match) {
      mapList.innerHTML = '<p class="empty">No match loaded.</p>';
      resetBans.hidden = true;
      return;
    }
    resetBans.hidden = !snapshot.showHeroBans;
    const teamALabel = match.teamA ? teamLabel(match.teamA) : "Team A";
    const teamBLabel = match.teamB ? teamLabel(match.teamB) : "Team B";
    if (!match.maps.length) {
      mapList.innerHTML = '<p class="empty">No map slots. Use Add map to create one.</p>';
      return;
    }
    mapList.innerHTML = match.maps.map((map, i) => mapCard(map, i, match, teamALabel, teamBLabel)).join("");
  }

  function teamLabel(id) {
    const team = snapshot.teams.find((item) => item.id === id);
    if (!team) return "Team";
    return [team.tag, team.name].filter(Boolean).join(" — ") || team.id;
  }

  function mapCard(map, i, match, teamALabel, teamBLabel) {
    const nameOptions = optionList(snapshot.mapNames, map.name);
    const extraName = map.name && !snapshot.mapNames.includes(map.name)
      ? '<option value="' + escapeHtml(map.name) + '" selected>' + escapeHtml(map.name) + "</option>"
      : "";
    const modeOptions = optionList(snapshot.modeNames, map.mode);
    const extraMode = map.mode && !snapshot.modeNames.includes(map.mode)
      ? '<option value="' + escapeHtml(map.mode) + '" selected>' + escapeHtml(map.mode) + "</option>"
      : "";
    const banAOptions = optionList(snapshot.heroes, map.banA);
    const extraBanA = map.banA && !snapshot.heroes.includes(map.banA)
      ? '<option value="' + escapeHtml(map.banA) + '" selected>' + escapeHtml(map.banA) + "</option>"
      : "";
    const banBOptions = optionList(snapshot.heroes, map.banB);
    const extraBanB = map.banB && !snapshot.heroes.includes(map.banB)
      ? '<option value="' + escapeHtml(map.banB) + '" selected>' + escapeHtml(map.banB) + "</option>"
      : "";
    const bans = snapshot.showHeroBans
      ? '<details class="bans"><summary>Hero bans</summary><div class="bans-body">' +
        '<div class="map-fields">' +
        '<div><label for="map-' + i + '-first-ban">First ban</label><select id="map-' + i + '-first-ban" data-action="set_first_ban_team" data-fields="index:' + i + '|int,team:#map-' + i + '-first-ban" data-confirm="Change this map first-ban team?">' +
        '<option value="none"' + (!map.firstBanTeam ? " selected" : "") + ">—</option>" +
        '<option value="a"' + (map.firstBanTeam === "A" ? " selected" : "") + ">" + escapeHtml(teamALabel) + "</option>" +
        '<option value="b"' + (map.firstBanTeam === "B" ? " selected" : "") + ">" + escapeHtml(teamBLabel) + "</option></select></div>" +
        '<div><label for="map-' + i + '-ban-a">' + escapeHtml(teamALabel) + ' ban</label><select id="map-' + i + '-ban-a" data-action="set_hero_ban" data-fields="index:' + i + '|int,team:a,hero:#map-' + i + '-ban-a" data-confirm="Set this hero ban?">' +
        '<option value="">—</option>' + extraBanA + banAOptions + "</select></div>" +
        '<div><label for="map-' + i + '-ban-b">' + escapeHtml(teamBLabel) + ' ban</label><select id="map-' + i + '-ban-b" data-action="set_hero_ban" data-fields="index:' + i + '|int,team:b,hero:#map-' + i + '-ban-b" data-confirm="Set this hero ban?">' +
        '<option value="">—</option>' + extraBanB + banBOptions + "</select></div>" +
        '</div></div></details>'
      : "";

    return '<article class="map-card" data-index="' + i + '" data-current="' + (match.currentMap === i ? "true" : "false") +
      '" data-complete="' + (map.completed ? "true" : "false") + '">' +
      '<div class="map-head"><p class="map-title">Map ' + (i + 1) + "</p>" +
      '<div class="map-badges"><span class="badge" data-on="' + (match.currentMap === i ? "true" : "false") + '">Current</span>' +
      '<span class="badge" data-on="' + (map.completed ? "true" : "false") + '">Complete</span></div></div>' +
      '<div class="map-fields">' +
      '<div><label for="map-' + i + '-name">Map name</label><select id="map-' + i + '-name" data-action="set_map_name" data-fields="index:' + i + '|int,value:#map-' + i + '-name" data-confirm="Change this map name and derived mode?">' +
      '<option value="">Select a map</option>' + extraName + nameOptions + "</select></div>" +
      '<div><label for="map-' + i + '-mode">Game mode</label><select id="map-' + i + '-mode" data-action="set_map_mode" data-fields="index:' + i + '|int,mode:#map-' + i + '-mode" data-confirm="Change this map game mode?">' +
      '<option value="">From map</option>' + extraMode + modeOptions + "</select></div>" +
      '<div><label for="map-' + i + '-chosen">Chosen by</label><select id="map-' + i + '-chosen" data-action="set_map_pick" data-fields="index:' + i + '|int,team:#map-' + i + '-chosen" data-confirm="Change this map picker?"' +
      (match.loserPicks ? ' data-always-disabled="true" disabled' : "") + ">" +
      '<option value="none"' + (!map.chosenBy ? " selected" : "") + ">None</option>" +
      '<option value="a"' + (map.chosenBy === "A" ? " selected" : "") + ">" + escapeHtml(teamALabel) + "</option>" +
      '<option value="b"' + (map.chosenBy === "B" ? " selected" : "") + ">" + escapeHtml(teamBLabel) + "</option></select></div>" +
      "</div>" +
      '<div class="map-fields">' +
      '<div class="switch-row"><div class="switch-copy"><strong>Current map</strong><small>Highlight on air</small></div>' +
      '<button type="button" class="switch" id="map-' + i + '-current" role="switch" aria-checked="' + (match.currentMap === i ? "true" : "false") +
      '" aria-label="Map ' + (i + 1) + ' current" data-kind="current" data-index="' + i + '"></button></div>' +
      '<div class="switch-row"><div class="switch-copy"><strong>Complete</strong><small>Counts toward score</small></div>' +
      '<button type="button" class="switch" id="map-' + i + '-complete" role="switch" aria-checked="' + (map.completed ? "true" : "false") +
      '" aria-label="Map ' + (i + 1) + ' complete" data-action="set_map_completed" data-fields="index:' + i + '|int,enabled:#map-' + i + '-complete|bool"></button></div>' +
      "</div>" +
      '<div class="map-scores">' +
      '<div><label for="map-' + i + '-score-a">' + escapeHtml(teamALabel) + ' score</label><input id="map-' + i + '-score-a" type="number" min="0" max="999" value="' + map.scoreA +
      '" data-action="set_map_scores" data-fields="index:' + i + '|int,score_a:#map-' + i + '-score-a|int,score_b:#map-' + i + '-score-b|int" data-confirm="Replace both scores for this map?"></div>' +
      '<span class="vs">VS</span>' +
      '<div><label for="map-' + i + '-score-b">' + escapeHtml(teamBLabel) + ' score</label><input id="map-' + i + '-score-b" type="number" min="0" max="999" value="' + map.scoreB +
      '" data-action="set_map_scores" data-fields="index:' + i + '|int,score_a:#map-' + i + '-score-a|int,score_b:#map-' + i + '-score-b|int" data-confirm="Replace both scores for this map?"></div>' +
      "</div>" +
      bans +
      '<div class="map-footer">' +
      '<button type="button" class="danger-quiet" data-action="remove_map" data-fields="index:' + i + '|int" data-confirm="Remove this map slot? This cannot be undone.">Remove map slot</button>' +
      "</div></article>";
  }

  async function press(action, fields = {}, options = {}) {
    if (!token || !online || pending) return;
    pending = true;
    clearAlert();
    const label = ACTION_LABEL[action] || action.replace(/_/g, " ");
    say("Sending…");
    syncButtons(true);

    const body = Object.assign({ action }, fields);
    if (options.confirm) body.confirm = true;
    body.timestamp = Math.floor(Date.now() / 1000);
    body.nonce = randomNonce();
    const text = JSON.stringify(body);
    const bodyHash = hex(sha256(encoder.encode(text)));
    const message =
      "FGC-CONTROL-V1\n" + body.timestamp + "\n" + body.nonce +
      "\nPOST\n/control\n" + bodyHash + "\n";
    const signature = hex(hmacSha256(encoder.encode(token), encoder.encode(message)));

    try {
      const response = await fetch("control", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "Authorization": "HMAC-SHA256 " + signature
        },
        body: text,
        cache: "no-store"
      });
      let detail = {};
      try { detail = await response.json(); } catch { /* keep the plain message */ }
      if (!response.ok) {
        lastUndo = null;
        const code = detail && detail.error;
        throw new Error(ERROR_TEXT[code] || "The controller rejected that press (" + response.status + ").");
      }
      online = true;
      setConnection("online");
      lastUndo = typeof detail.undo === "string" ? detail.undo : null;
      const done = label + " applied.";
      say(lastUndo ? done + " Undo is available." : done, "success");
    } catch (error) {
      say("The change failed.");
      warn(error instanceof Error ? error.message : "The press failed. Check the connection and try again.");
    } finally {
      pending = false;
      syncButtons(true);
      refreshData(true);
      window.setTimeout(() => {
        if (!pending) refreshData(true);
      }, 700);
    }
  }

  for (let i = 0; i < tabs.length; i++) {
    const tab = tabs[i];
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", (event) => {
      let next = null;
      if (event.key === "ArrowRight") next = tabs[(i + 1) % tabs.length];
      else if (event.key === "ArrowLeft") next = tabs[(i - 1 + tabs.length) % tabs.length];
      else if (event.key === "Home") next = tabs[0];
      else if (event.key === "End") next = tabs[tabs.length - 1];
      if (next) {
        event.preventDefault();
        selectTab(next, true);
      }
    });
  }

  unlockForm.addEventListener("submit", (event) => {
    event.preventDefault();
    const entered = tokenInput.value.trim();
    if (!entered) {
      warn("Enter the control password from Settings → Local control.");
      return;
    }
    token = entered;
    tokenInput.value = "";
    setSession(true);
    clearAlert();
    syncButtons(true);
    say("Loading…");
    refreshData(true).finally(() => {
      if (!pending) syncButtons();
    });
  });

  disconnect.addEventListener("click", () => {
    token = null;
    lastUndo = null;
    if (prepared) closeConfirm(false);
    tokenInput.value = "";
    setSession(false);
    clearAlert();
    syncButtons();
    tokenInput.focus();
  });

  matchControls.addEventListener("click", (event) => {
    const button = event.target.closest("button");
    if (!button || button.disabled) return;
    if (button.dataset.kind === "current") {
      const index = Number(button.dataset.index);
      const isCurrent = button.getAttribute("aria-checked") === "true";
      press(isCurrent ? "clear_current_map" : "set_current_map", isCurrent ? {} : { index });
      return;
    }
    const action = button.dataset.action;
    if (!action) return;
    if (button.getAttribute("role") === "switch") {
      button.setAttribute("aria-checked", button.getAttribute("aria-checked") === "true" ? "false" : "true");
    }
    const fields = Object.assign({}, collectFields(button.dataset.fields));
    if (action === "set_scene") fields.scene = button.dataset.scene;
    if (button.dataset.confirm) prepare(button, action, fields);
    else press(action, fields);
  });

  matchControls.addEventListener("change", (event) => {
    const control = event.target;
    if (!control.matches("input, select, textarea")) return;
    const action = control.dataset.action;
    if (!action) return;
    const fields = collectFields(control.dataset.fields);
    if (control.dataset.confirm) prepare(control, action, fields);
    else press(action, fields);
  });

  document.getElementById("add-map").addEventListener("click", () => {
    const index = snapshot && snapshot.match ? snapshot.match.maps.length : 0;
    const add = document.getElementById("add-map");
    add.dataset.confirm = "Insert a new map slot?";
    prepare(add, "insert_map", { index });
  });

  confirmApply.addEventListener("click", () => {
    if (!prepared) return;
    const { action, fields, button } = prepared;
    closeConfirm(false);
    press(action, fields, { confirm: true });
    button.focus();
  });
  confirmCancel.addEventListener("click", () => closeConfirm(true));
  undoButton.addEventListener("click", () => {
    if (!lastUndo) return;
    const undo = lastUndo;
    lastUndo = null;
    press("undo", { undo });
  });

  selectTab(tabs[0]);
  syncButtons();
  checkConnection();
  refreshData(true);
  window.setInterval(() => refreshData(false), 5000);
})();
</script>
</body>
</html>
"####;
