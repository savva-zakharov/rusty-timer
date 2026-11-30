"use strict";
// Saved settings for the wasm code (see src/settings.rs): one localStorage
// entry of key=value lines. Load after gl.js and before load(), like audio.js.

const settings_key = "rusty-timer-settings";
let settings_bytes = null;

function settings_string(ptr, len) {
    return new TextDecoder().decode(new Uint8Array(wasm_memory.buffer, ptr, len).slice());
}

function settings_len() {
    let text = null;
    try { text = localStorage.getItem(settings_key); } catch (e) { /* storage blocked */ }
    settings_bytes = text === null ? null : new TextEncoder().encode(text);
    return settings_bytes ? settings_bytes.length : -1;
}

function settings_read(dest) {
    if (settings_bytes) new Uint8Array(wasm_memory.buffer, dest, settings_bytes.length).set(settings_bytes);
    settings_bytes = null;
}

function settings_write(ptr, len) {
    try { localStorage.setItem(settings_key, settings_string(ptr, len)); } catch (e) { /* storage blocked */ }
}

// Keep the screen awake while the timer is open, where the browser allows it.
let wake_lock = null;
async function settings_wake() {
    try {
        if ("wakeLock" in navigator && document.visibilityState === "visible" && !wake_lock) {
            wake_lock = await navigator.wakeLock.request("screen");
            wake_lock.addEventListener("release", () => { wake_lock = null; });
        }
    } catch (e) { /* not allowed: the phone's own screen timeout applies */ }
}
document.addEventListener("visibilitychange", settings_wake);
document.addEventListener("pointerdown", settings_wake);

function settings_register_plugin(importObject) {
    importObject.env.settings_len = settings_len;
    importObject.env.settings_read = settings_read;
    importObject.env.settings_write = settings_write;
}

// (named apart from audio.js's register_plugin: both are globals.)
miniquad_add_plugin({ register_plugin: settings_register_plugin, version: 1, name: "rusty_settings" });
