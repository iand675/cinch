/**
 * cinch-live.js — Self-contained ES2020 client for Cinch Web Channels & LiveView.
 *
 * Implements:
 *   - `CinchLiveSocket`: multiplexed WebSocket transport with Phoenix-v2-compatible
 *     5-tuple frames `[join_ref, ref, topic, event, payload]`, heartbeat ACK
 *     detection, exponential jittered reconnect backoff, and `online`/`visibilitychange`
 *     recovery.
 *   - `CinchChannel` & `CinchPush`: topic subscriptions, automatic rejoin, and
 *     timeout-guarded request/reply promises (`.receive("ok"|"error"|"timeout", fn)`).
 *   - `LiveView` runtime: static/dynamic `[static[], dynamicSlots]` and `{ s, "0": ... }`
 *     diff caching & merging, `<template>` fragment parsing, keyed DOM morphing,
 *     focus & selection preservation, `phx-hook` lifecycle callbacks, `phx-update`
 *     modes (`replace`, `ignore`, `append`, `prepend`), `phx-*` / `data-cinch-*`
 *     delegated events, `phx-debounce` / `phx-throttle`, `phx-disable-with`, and
 *     form serialization.
 */
(function (globalScope) {
  "use strict";

  const DEFAULT_HEARTBEAT_MS = 30000;
  const DEFAULT_TIMEOUT_MS = 10000;
  const RECONNECT_STEPS_MS = [10, 50, 100, 150, 200, 500, 1000, 2000, 5000];
  const MAX_RECONNECT_MS = 10000;

  const CHANNEL_STATES = Object.freeze({
    closed: "closed",
    errored: "errored",
    joined: "joined",
    joining: "joining",
    leaving: "leaving",
  });

  const CHANNEL_EVENTS = Object.freeze({
    close: "phx_close",
    error: "phx_error",
    join: "phx_join",
    reply: "phx_reply",
    leave: "phx_leave",
  });

  const PHX_EVENT_ATTRS = Object.freeze([
    "click",
    "change",
    "submit",
    "blur",
    "focus",
    "keydown",
    "keyup",
  ]);

  const VOID_TAGS = new Set([
    "AREA",
    "BASE",
    "BR",
    "COL",
    "EMBED",
    "HR",
    "IMG",
    "INPUT",
    "LINK",
    "META",
    "PARAM",
    "SOURCE",
    "TRACK",
    "WBR",
  ]);

  const SELECTION_SUPPORTED_TYPES = new Set([
    "text",
    "search",
    "url",
    "tel",
    "password",
  ]);

  function isPlainObject(val) {
    return val !== null && typeof val === "object" && !Array.isArray(val);
  }

  function hasOwn(obj, key) {
    return Object.prototype.hasOwnProperty.call(obj, key);
  }

  function jitteredBackoff(tries) {
    const idx = Math.min(Math.max(0, tries - 1), RECONNECT_STEPS_MS.length - 1);
    const base = idx < RECONNECT_STEPS_MS.length ? RECONNECT_STEPS_MS[idx] : MAX_RECONNECT_MS;
    const clamped = Math.min(base, MAX_RECONNECT_MS);
    const jitter = clamped * 0.15 * (Math.random() * 2 - 1);
    return Math.max(10, Math.round(clamped + jitter));
  }

  function resolveSocketUrl(endPoint, params) {
    if (/^wss?:\/\//i.test(endPoint)) {
      const url = new URL(endPoint);
      appendQueryParams(url, params);
      return url.toString();
    }
    const loc = globalScope.location;
    if (!loc) {
      const url = new URL(endPoint, "ws://localhost");
      appendQueryParams(url, params);
      return url.toString();
    }
    const proto = loc.protocol === "https:" ? "wss:" : "ws:";
    const path = endPoint.startsWith("/") ? endPoint : "/" + endPoint;
    const url = new URL(proto + "//" + loc.host + path);
    appendQueryParams(url, params);
    return url.toString();
  }

  function appendQueryParams(url, params) {
    if (!params) return;
    const resolved = typeof params === "function" ? params() : params;
    if (!isPlainObject(resolved)) return;
    for (const [k, v] of Object.entries(resolved)) {
      if (v !== undefined && v !== null) {
        url.searchParams.set(k, String(v));
      }
    }
  }

  function encodeWireFrame(joinRef, ref, topic, event, payload) {
    return JSON.stringify([joinRef, ref, topic, event, payload === undefined ? {} : payload]);
  }

  function decodeWireFrame(raw) {
    const data = typeof raw === "string" ? JSON.parse(raw) : raw;
    if (!Array.isArray(data) || data.length < 5) {
      throw new Error("Invalid Cinch wire frame: expected 5-element JSON array");
    }
    return {
      joinRef: data[0] === undefined ? null : data[0],
      ref: data[1] === undefined ? null : data[1],
      topic: String(data[2]),
      event: String(data[3]),
      payload: data[4] === undefined ? {} : data[4],
    };
  }

  /**
   * Normalize both compact tuple `[static[], dynamicSlots]` and object `{ s, "0": ... }`
   * payloads into canonical object form `{ s?, "0"?, ... }`.
   */
  function normalizeTreePayload(node) {
    if (node === null || node === undefined) {
      return "";
    }
    if (typeof node === "string" || typeof node === "number" || typeof node === "boolean") {
      return String(node);
    }
    if (Array.isArray(node)) {
      // Compact 2-element tuple: [staticArray | null, dynamicSlotsArray | dynamicSlotsMap]
      if (node.length === 2 && (node[0] === null || Array.isArray(node[0]))) {
        const out = {};
        if (Array.isArray(node[0])) {
          out.s = node[0];
        }
        const dyn = node[1];
        if (Array.isArray(dyn)) {
          for (let i = 0; i < dyn.length; i++) {
            out[String(i)] = normalizeTreePayload(dyn[i]);
          }
        } else if (isPlainObject(dyn)) {
          for (const [k, v] of Object.entries(dyn)) {
            out[k] = /^\d+$/.test(k) ? normalizeTreePayload(v) : v;
          }
        }
        return out;
      }
      return node.map((item) => normalizeTreePayload(item));
    }
    if (isPlainObject(node)) {
      const out = {};
      for (const [k, v] of Object.entries(node)) {
        if (/^\d+$/.test(k)) {
          out[k] = normalizeTreePayload(v);
        } else if (k === "d" && Array.isArray(v)) {
          out.d = v.map((row) =>
            Array.isArray(row)
              ? row.map((cell) => normalizeTreePayload(cell))
              : normalizeTreePayload(row)
          );
        } else if (k === "c" && isPlainObject(v)) {
          const comps = {};
          for (const [cid, ctree] of Object.entries(v)) {
            comps[cid] = normalizeTreePayload(ctree);
          }
          out.c = comps;
        } else {
          out[k] = v;
        }
      }
      return out;
    }
    return String(node);
  }

  /**
   * Recursively merge an incoming LiveView diff into a cached template tree,
   * preserving previously sent `s` static chunks when omitted.
   */
  function mergeDiff(prev, rawDiff) {
    const diff = normalizeTreePayload(rawDiff);
    if (typeof diff !== "object" || diff === null || Array.isArray(diff)) {
      return diff;
    }
    if (!isPlainObject(prev)) {
      return diff;
    }
    // If fingerprint `t` changed or a fresh `s` static array arrived for a new branch,
    // start from diff's static chunks while preserving component cache unless overridden.
    const next =
      (diff.s && (!prev.s || (diff.t !== undefined && diff.t !== prev.t)))
        ? {}
        : Object.assign({}, prev);

    if (diff.s) next.s = diff.s;
    if (diff.t !== undefined) next.t = diff.t;
    if (diff.title !== undefined) next.title = diff.title;
    if (diff.e !== undefined) next.e = diff.e;

    if (isPlainObject(diff.c)) {
      const mergedComps = isPlainObject(prev.c) ? Object.assign({}, prev.c) : {};
      for (const [cid, cdiff] of Object.entries(diff.c)) {
        mergedComps[cid] = mergeDiff(mergedComps[cid], cdiff);
      }
      next.c = mergedComps;
    } else if (prev.c && !next.c) {
      next.c = prev.c;
    }

    if (Array.isArray(diff.k)) {
      next.k = diff.k;
    }

    if (Array.isArray(diff.d)) {
      const prevRows = Array.isArray(prev.d) ? prev.d : [];
      next.d = diff.d.map((row, idx) => {
        if (isPlainObject(row) && !Array.isArray(row)) {
          return mergeDiff(prevRows[idx], row);
        }
        return row;
      });
    }

    for (const [k, v] of Object.entries(diff)) {
      if (/^\d+$/.test(k)) {
        next[k] = isPlainObject(v) && isPlainObject(next[k]) ? mergeDiff(next[k], v) : v;
      }
    }
    return next;
  }

  /**
   * Render a normalized `RenderedNode` tree into an HTML string by interleaving
   * cached `s` static chunks and dynamic slots `"0"`, `"1"`, ...
   */
  function renderTree(rawTree, rootComponents) {
    const tree = normalizeTreePayload(rawTree);
    if (typeof tree === "string") return tree;
    if (Array.isArray(tree)) {
      return tree.map((item) => renderTree(item, rootComponents)).join("");
    }
    if (!isPlainObject(tree)) return "";

    const components = isPlainObject(tree.c)
      ? Object.assign({}, rootComponents || {}, tree.c)
      : rootComponents || {};

    // Comprehension node: { s: [...], d: [[slot0, slot1, ...], ...], k?: [...] }
    if (Array.isArray(tree.d)) {
      const statics = Array.isArray(tree.s) ? tree.s : [];
      let out = "";
      for (let r = 0; r < tree.d.length; r++) {
        const row = tree.d[r];
        if (Array.isArray(row)) {
          out += renderWithStatics(statics, row, components);
        } else if (isPlainObject(row)) {
          out += renderTree(Object.assign({ s: statics }, row), components);
        } else {
          out += String(row == null ? "" : row);
        }
      }
      return out;
    }

    if (Array.isArray(tree.s)) {
      const slots = [];
      for (let i = 0; i < tree.s.length - 1; i++) {
        const key = String(i);
        slots.push(hasOwn(tree, key) ? tree[key] : "");
      }
      return renderWithStatics(tree.s, slots, components);
    }

    // Fallback: concatenate numeric keys in ascending order
    const numKeys = Object.keys(tree)
      .filter((k) => /^\d+$/.test(k))
      .sort((a, b) => Number(a) - Number(b));
    return numKeys.map((k) => renderSlot(tree[k], components)).join("");
  }

  function renderWithStatics(statics, slots, components) {
    if (statics.length === 0) {
      return slots.map((s) => renderSlot(s, components)).join("");
    }
    let html = statics[0] || "";
    for (let i = 0; i < statics.length - 1; i++) {
      html += renderSlot(slots[i], components);
      html += statics[i + 1] || "";
    }
    return html;
  }

  function renderSlot(slot, components) {
    if (slot === null || slot === undefined) return "";
    if (typeof slot === "string") return slot;
    if (typeof slot === "number" && components && hasOwn(components, String(slot))) {
      return renderTree(components[String(slot)], components);
    }
    if (typeof slot === "number" || typeof slot === "boolean") return String(slot);
    if (Array.isArray(slot) || isPlainObject(slot)) {
      return renderTree(slot, components);
    }
    return String(slot);
  }

  // ---------------------------------------------------------------------------
  // Focus / Selection preservation & Keyed DOM Morphing
  // ---------------------------------------------------------------------------

  function supportsSelection(el) {
    if (!el || typeof el.selectionStart !== "number") return false;
    if (el.tagName === "TEXTAREA") return true;
    if (el.tagName === "INPUT") {
      const t = (el.type || "text").toLowerCase();
      return SELECTION_SUPPORTED_TYPES.has(t);
    }
    return false;
  }

  function captureFocusState(root) {
    const doc = root.ownerDocument || globalScope.document;
    if (!doc) return null;
    const active = doc.activeElement;
    if (!active || (active !== root && !root.contains(active))) return null;
    const state = {
      el: active,
      id: active.id || null,
      tag: active.tagName,
      name: active.getAttribute ? active.getAttribute("name") : null,
      selectionStart: null,
      selectionEnd: null,
      selectionDirection: null,
      scrollTop: active.scrollTop || 0,
      scrollLeft: active.scrollLeft || 0,
    };
    if (supportsSelection(active)) {
      try {
        state.selectionStart = active.selectionStart;
        state.selectionEnd = active.selectionEnd;
        state.selectionDirection = active.selectionDirection || "none";
      } catch (_) {
        // Ignore input types that disallow selection read
      }
    }
    return state;
  }

  function restoreFocusState(root, state) {
    if (!state) return;
    const doc = root.ownerDocument || globalScope.document;
    if (!doc) return;
    let target = state.el && state.el.isConnected && root.contains(state.el) ? state.el : null;
    if (!target && state.id) {
      target = root.querySelector("#" + cssEscape(state.id));
    }
    if (!target && state.name) {
      target = root.querySelector(
        state.tag.toLowerCase() + '[name="' + cssEscapeAttr(state.name) + '"]'
      );
    }
    if (!target) return;

    if (doc.activeElement !== target && typeof target.focus === "function") {
      try {
        target.focus({ preventScroll: true });
      } catch (_) {
        target.focus();
      }
    }
    if (state.selectionStart !== null && supportsSelection(target)) {
      const len = typeof target.value === "string" ? target.value.length : 0;
      const start = Math.min(state.selectionStart, len);
      const end = Math.min(state.selectionEnd === null ? start : state.selectionEnd, len);
      try {
        target.setSelectionRange(start, end, state.selectionDirection || "none");
      } catch (_) {
        // Ignore browsers blocking setSelectionRange
      }
    }
    if (typeof target.scrollTop === "number") target.scrollTop = state.scrollTop;
    if (typeof target.scrollLeft === "number") target.scrollLeft = state.scrollLeft;
  }

  function cssEscape(str) {
    if (globalScope.CSS && typeof globalScope.CSS.escape === "function") {
      return globalScope.CSS.escape(str);
    }
    return String(str).replace(/[^a-zA-Z0-9_-]/g, "\\$&");
  }

  function cssEscapeAttr(str) {
    return String(str).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
  }

  function getNodeKey(node) {
    if (!node || node.nodeType !== 1) return null;
    return (
      node.getAttribute("data-phx-key") ||
      node.getAttribute("phx-key") ||
      node.getAttribute("data-cinch-key") ||
      node.getAttribute("id") ||
      null
    );
  }

  function getUpdateMode(el) {
    if (!el || el.nodeType !== 1) return "replace";
    return (
      el.getAttribute("phx-update") ||
      el.getAttribute("data-cinch-update") ||
      "replace"
    );
  }

  function isStaticTracked(el) {
    return (
      el &&
      el.nodeType === 1 &&
      (el.hasAttribute("data-phx-static") || el.hasAttribute("phx-track-static"))
    );
  }

  function syncAttributes(fromEl, toEl, doc) {
    const active = doc && doc.activeElement === fromEl;
    const fromAttrs = fromEl.attributes;
    const toAttrs = toEl.attributes;

    // Remove attributes no longer present (preserving runtime-only data-cinch-dirty / disabled tracking)
    for (let i = fromAttrs.length - 1; i >= 0; i--) {
      const name = fromAttrs[i].name;
      if (!toEl.hasAttribute(name)) {
        if (name === "data-cinch-dirty" || name === "data-phx-disabled") continue;
        fromEl.removeAttribute(name);
      }
    }

    // Set or update attributes
    for (let i = 0; i < toAttrs.length; i++) {
      const { name, value } = toAttrs[i];
      if (name === "value") continue;
      if (fromEl.getAttribute(name) !== value) {
        fromEl.setAttribute(name, value);
      }
    }

    // Synchronize live form element properties carefully
    const tag = fromEl.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
      const type = (fromEl.type || "").toLowerCase();
      if (tag === "INPUT" && (type === "checkbox" || type === "radio")) {
        const nextChecked = toEl.hasAttribute("checked");
        if (!active && fromEl.checked !== nextChecked) {
          fromEl.checked = nextChecked;
        }
      } else if (tag !== "SELECT") {
        const hasVal = toEl.hasAttribute("value") || tag === "TEXTAREA";
        const nextVal =
          tag === "TEXTAREA" ? toEl.textContent : toEl.getAttribute("value") || "";
        const skipFocusedClobber =
          active &&
          fromEl.getAttribute("data-cinch-dirty") === "1" &&
          !toEl.hasAttribute("data-cinch-force-value");
        if (hasVal && !skipFocusedClobber && fromEl.value !== nextVal) {
          fromEl.value = nextVal;
        }
        if (tag === "INPUT" && toEl.hasAttribute("value")) {
          if (fromEl.getAttribute("value") !== toEl.getAttribute("value")) {
            fromEl.setAttribute("value", toEl.getAttribute("value"));
          }
        } else if (tag === "INPUT" && fromEl.hasAttribute("value")) {
          fromEl.removeAttribute("value");
        }
      }
      if (fromEl.disabled !== toEl.hasAttribute("disabled") && !fromEl.hasAttribute("data-phx-disabled")) {
        fromEl.disabled = toEl.hasAttribute("disabled");
      }
    } else if (tag === "OPTION") {
      const nextSelected = toEl.hasAttribute("selected");
      if (fromEl.selected !== nextSelected) {
        fromEl.selected = nextSelected;
      }
    }
  }

  function parseHtmlToChildren(doc, html) {
    const tpl = doc.createElement("template");
    tpl.innerHTML = html;
    return Array.from(tpl.content.childNodes);
  }

  /**
   * Keyed, focus-preserving DOM morpher between an existing DOM container/element
   * and an HTML string or DocumentFragment/array of target child nodes.
   */
  function morphDOM(rootEl, htmlOrFragment, callbacks) {
    const doc = rootEl.ownerDocument || globalScope.document;
    if (!doc) return;

    const focusState = captureFocusState(rootEl);
    const targetNodes =
      typeof htmlOrFragment === "string"
        ? parseHtmlToChildren(doc, htmlOrFragment)
        : htmlOrFragment && htmlOrFragment.childNodes
        ? Array.from(htmlOrFragment.childNodes)
        : Array.isArray(htmlOrFragment)
        ? htmlOrFragment
        : [htmlOrFragment];

    const lifecycle = callbacks || {};
    morphChildren(rootEl, targetNodes, doc, lifecycle);
    restoreFocusState(rootEl, focusState);
  }

  function morphChildren(parentEl, targetNodes, doc, lifecycle) {
    const mode = getUpdateMode(parentEl);
    if (mode === "ignore") return;

    if (mode === "append" || mode === "prepend") {
      morphStreamChildren(parentEl, targetNodes, mode, doc, lifecycle);
      return;
    }

    const oldNodes = Array.from(parentEl.childNodes);
    const keyedOld = new Map();
    for (const n of oldNodes) {
      const k = getNodeKey(n);
      if (k !== null && !keyedOld.has(k)) {
        keyedOld.set(k, n);
      }
    }

    const matchedOld = new Set();
    const nextOrder = [];

    for (let i = 0; i < targetNodes.length; i++) {
      const toNode = targetNodes[i];
      const key = getNodeKey(toNode);
      let fromNode = null;

      if (key !== null && keyedOld.has(key)) {
        const candidate = keyedOld.get(key);
        if (candidate.nodeName === toNode.nodeName) {
          fromNode = candidate;
          matchedOld.add(candidate);
        }
      }

      if (!fromNode && i < oldNodes.length) {
        const candidate = oldNodes[i];
        const candKey = getNodeKey(candidate);
        if (
          !matchedOld.has(candidate) &&
          candKey === null &&
          candidate.nodeType === toNode.nodeType &&
          candidate.nodeName === toNode.nodeName
        ) {
          fromNode = candidate;
          matchedOld.add(candidate);
        }
      }

      if (!fromNode) {
        // Fallback: find first unmatched sibling with same type/tag and no conflicting key
        for (let j = 0; j < oldNodes.length; j++) {
          const candidate = oldNodes[j];
          if (
            !matchedOld.has(candidate) &&
            getNodeKey(candidate) === null &&
            key === null &&
            candidate.nodeType === toNode.nodeType &&
            candidate.nodeName === toNode.nodeName
          ) {
            fromNode = candidate;
            matchedOld.add(candidate);
            break;
          }
        }
      }

      if (fromNode) {
        morphNode(fromNode, toNode, doc, lifecycle);
        nextOrder.push({ node: fromNode, isNew: false });
      } else {
        const imported = doc.importNode ? doc.importNode(toNode, true) : toNode.cloneNode(true);
        nextOrder.push({ node: imported, isNew: true });
      }
    }

    // Remove unmatched old nodes (invoking destroyed hook callbacks)
    for (const oldNode of oldNodes) {
      if (!matchedOld.has(oldNode)) {
        if (typeof lifecycle.onBeforeRemove === "function") {
          lifecycle.onBeforeRemove(oldNode);
        }
        parentEl.removeChild(oldNode);
      }
    }

    // Reorder / insert surviving and new nodes
    for (let i = 0; i < nextOrder.length; i++) {
      const entry = nextOrder[i];
      const refNode = parentEl.childNodes[i] || null;
      if (entry.node !== refNode) {
        parentEl.insertBefore(entry.node, refNode);
      }
      if (entry.isNew && typeof lifecycle.onMounted === "function") {
        lifecycle.onMounted(entry.node);
      }
    }
  }

  function morphStreamChildren(parentEl, targetNodes, mode, doc, lifecycle) {
    const existingByKey = new Map();
    for (const n of Array.from(parentEl.childNodes)) {
      const k = getNodeKey(n);
      if (k !== null) existingByKey.set(k, n);
    }

    const toInsert = [];
    for (const toNode of targetNodes) {
      const k = getNodeKey(toNode);
      if (k !== null && existingByKey.has(k)) {
        morphNode(existingByKey.get(k), toNode, doc, lifecycle);
      } else {
        const imported = doc.importNode ? doc.importNode(toNode, true) : toNode.cloneNode(true);
        toInsert.push(imported);
      }
    }

    if (mode === "prepend") {
      const first = parentEl.firstChild;
      for (const n of toInsert) {
        parentEl.insertBefore(n, first);
        if (typeof lifecycle.onMounted === "function") lifecycle.onMounted(n);
      }
    } else {
      for (const n of toInsert) {
        parentEl.appendChild(n);
        if (typeof lifecycle.onMounted === "function") lifecycle.onMounted(n);
      }
    }
  }

  function morphNode(fromNode, toNode, doc, lifecycle) {
    if (fromNode.nodeType === 3 || fromNode.nodeType === 8) {
      if (fromNode.nodeValue !== toNode.nodeValue) {
        fromNode.nodeValue = toNode.nodeValue;
      }
      return;
    }
    if (fromNode.nodeType !== 1) return;

    const mode = getUpdateMode(fromNode);
    if (mode === "ignore") return;

    if (typeof lifecycle.onBeforeUpdate === "function") {
      lifecycle.onBeforeUpdate(fromNode, toNode);
    }

    syncAttributes(fromNode, toNode, doc);

    if (fromNode.tagName === "TEXTAREA") {
      // Textarea text content is already synced via value in syncAttributes
      if (typeof lifecycle.onUpdated === "function") {
        lifecycle.onUpdated(fromNode);
      }
      return;
    }

    if (!VOID_TAGS.has(fromNode.tagName)) {
      morphChildren(fromNode, Array.from(toNode.childNodes), doc, lifecycle);
    }

    if (typeof lifecycle.onUpdated === "function") {
      lifecycle.onUpdated(fromNode);
    }
  }

  // ---------------------------------------------------------------------------
  // Form Serialization & Delegated Attribute Helpers
  // ---------------------------------------------------------------------------

  function extractPhxValues(el) {
    const values = {};
    if (!el || !el.attributes) return values;
    for (let i = 0; i < el.attributes.length; i++) {
      const { name, value } = el.attributes[i];
      if (name.startsWith("phx-value-")) {
        values[name.slice("phx-value-".length)] = value;
      } else if (name.startsWith("data-cinch-value-")) {
        values[name.slice("data-cinch-value-".length)] = value;
      }
    }
    return values;
  }

  function getDirectiveAttr(el, name) {
    if (!el || el.nodeType !== 1) return null;
    const phx = el.getAttribute("phx-" + name);
    if (phx !== null) return phx;
    return el.getAttribute("data-cinch-" + name);
  }

  function serializeForm(form, submitter, targetName) {
    const out = {};
    if (!form) return out;
    const FD = globalScope.FormData;
    let usedFormData = false;
    if (typeof FD === "function") {
      try {
        const fd = submitter ? safeFormData(FD, form, submitter) : new FD(form);
        usedFormData = true;
        for (const [rawKey, rawVal] of fd.entries()) {
          if (typeof globalScope.File === "function" && rawVal instanceof globalScope.File) {
            continue;
          }
          if (rawKey.endsWith("[]")) {
            const base = rawKey.slice(0, -2);
            if (!Array.isArray(out[base])) out[base] = [];
            out[base].push(String(rawVal));
          } else if (hasOwn(out, rawKey)) {
            out[rawKey] = String(rawVal);
          } else {
            out[rawKey] = String(rawVal);
          }
        }
      } catch (_) {
        usedFormData = false;
      }
    }
    if (!usedFormData && form.elements) {
      for (let i = 0; i < form.elements.length; i++) {
        const field = form.elements[i];
        if (!field.name || field.disabled) continue;
        if ((field.type === "checkbox" || field.type === "radio") && !field.checked) continue;
        if (field.name.endsWith("[]")) {
          const base = field.name.slice(0, -2);
          if (!Array.isArray(out[base])) out[base] = [];
          out[base].push(String(field.value));
        } else {
          out[field.name] = String(field.value);
        }
      }
    }
    if (targetName) {
      out._target = [targetName];
    }
    return out;
  }

  function safeFormData(FD, form, submitter) {
    try {
      return new FD(form, submitter);
    } catch (_) {
      return new FD(form);
    }
  }

  // ---------------------------------------------------------------------------
  // CinchPush & CinchChannel
  // ---------------------------------------------------------------------------

  class CinchPush {
    constructor(channel, event, payloadFn, timeoutMs) {
      this.channel = channel;
      this.event = event;
      this.payloadFn =
        typeof payloadFn === "function" ? payloadFn : () => (payloadFn === undefined ? {} : payloadFn);
      this.timeoutMs = timeoutMs || DEFAULT_TIMEOUT_MS;
      this.receivedResp = null;
      this.recHooks = [];
      this.ref = null;
      this.refEvent = null;
      this.timeoutTimer = null;
      this.sent = false;
    }

    resend(timeoutMs) {
      this.timeoutMs = timeoutMs || this.timeoutMs;
      this.reset();
      this.send();
    }

    send() {
      if (this._hasReceived("timeout")) return;
      this.startTimeout();
      this.sent = true;
      this.channel.socket.push({
        topic: this.channel.topic,
        event: this.event,
        payload: this.payloadFn(),
        ref: this.ref,
        joinRef: this.channel.joinRef(),
      });
    }

    receive(status, callback) {
      if (this._hasReceived(status)) {
        callback(this.receivedResp.response);
      }
      this.recHooks.push({ status, callback });
      return this;
    }

    toPromise() {
      return new Promise((resolve, reject) => {
        this.receive("ok", resolve)
          .receive("error", reject)
          .receive("timeout", () => reject(new Error("Push timed out: " + this.event)));
      });
    }

    reset() {
      this.cancelRefEvent();
      this.ref = null;
      this.refEvent = null;
      this.receivedResp = null;
      this.sent = false;
    }

    matchReceive(resp) {
      const { status, response } = resp;
      for (const hook of this.recHooks) {
        if (hook.status === status) {
          hook.callback(response);
        }
      }
    }

    cancelRefEvent() {
      if (!this.refEvent) return;
      this.channel.off(this.refEvent);
    }

    cancelTimeout() {
      if (this.timeoutTimer !== null) {
        clearTimeout(this.timeoutTimer);
        this.timeoutTimer = null;
      }
    }

    startTimeout() {
      this.cancelTimeout();
      this.ref = this.channel.socket.makeRef();
      this.refEvent = this.channel.replyEventName(this.ref);

      this.channel.on(this.refEvent, (payload) => {
        this.cancelRefEvent();
        this.cancelTimeout();
        this.receivedResp = payload;
        this.matchReceive(payload);
      });

      this.timeoutTimer = setTimeout(() => {
        this.trigger("timeout", {});
      }, this.timeoutMs);
    }

    _hasReceived(status) {
      return this.receivedResp !== null && this.receivedResp.status === status;
    }

    trigger(status, response) {
      if (this.refEvent) {
        this.channel.trigger(this.refEvent, { status, response });
      }
    }
  }

  class CinchChannel {
    constructor(topic, params, socket) {
      this.topic = topic;
      this.params = typeof params === "function" ? params : () => params || {};
      this.socket = socket;
      this.state = CHANNEL_STATES.closed;
      this.bindings = [];
      this.bindingRef = 0;
      this.timeout = socket.timeoutMs;
      this.joinedOnce = false;
      this.joinPush = new CinchPush(this, CHANNEL_EVENTS.join, this.params, this.timeout);
      this.pushBuffer = [];
      this.stateChangeRefs = [];
      this.rejoinTimer = null;

      this.joinPush.receive("ok", () => {
        this.state = CHANNEL_STATES.joined;
        this._clearRejoinTimer();
        this._flushPushBuffer();
      });

      this.joinPush.receive("error", () => {
        this.state = CHANNEL_STATES.errored;
        if (this.socket.isConnected()) {
          this._scheduleRejoin();
        }
      });

      this.joinPush.receive("timeout", () => {
        if (this.state !== CHANNEL_STATES.joining) return;
        this.state = CHANNEL_STATES.errored;
        this._leaveOpenTopic();
        if (this.socket.isConnected()) {
          this._scheduleRejoin();
        }
      });

      this.onClose(() => {
        this._cleanupTimers();
        this.state = CHANNEL_STATES.closed;
        this.socket._removeChannel(this);
      });

      this.onError(() => {
        if (this.isLeaving() || this.isClosed()) return;
        this.state = CHANNEL_STATES.errored;
        if (this.socket.isConnected()) {
          this._scheduleRejoin();
        }
      });

      this.on(CHANNEL_EVENTS.reply, (payload, ref, joinRef) => {
        this.trigger(this.replyEventName(ref), payload, ref, joinRef);
      });
    }

    join(timeoutMs) {
      if (this.joinedOnce) {
        throw new Error("CinchChannel.join() may only be called once per channel instance");
      }
      this.timeout = timeoutMs || this.timeout;
      this.joinedOnce = true;
      if (this.socket.isConnected()) {
        this._rejoin();
      } else {
        this.state = CHANNEL_STATES.joining;
      }
      return this.joinPush;
    }

    leave(timeoutMs) {
      this._clearRejoinTimer();
      this.state = CHANNEL_STATES.leaving;
      const onClose = () => {
        this.trigger(CHANNEL_EVENTS.close, "leave", this.joinRef());
      };
      const leavePush = new CinchPush(
        this,
        CHANNEL_EVENTS.leave,
        {},
        timeoutMs || this.timeout
      );
      leavePush.receive("ok", onClose).receive("timeout", onClose);
      leavePush.send();
      if (!this._canPush()) {
        leavePush.trigger("ok", {});
      }
      return leavePush;
    }

    push(event, payload, timeoutMs) {
      if (!this.joinedOnce) {
        throw new Error("Tried to push '" + event + "' to '" + this.topic + "' before joining");
      }
      const pushEvent = new CinchPush(this, event, payload, timeoutMs || this.timeout);
      if (this._canPush()) {
        pushEvent.send();
      } else {
        pushEvent.startTimeout();
        this.pushBuffer.push(pushEvent);
      }
      return pushEvent;
    }

    on(event, callback) {
      const ref = ++this.bindingRef;
      this.bindings.push({ event, ref, callback });
      return ref;
    }

    off(event, ref) {
      this.bindings = this.bindings.filter(
        (b) => !(b.event === event && (ref === undefined || b.ref === ref))
      );
    }

    onClose(callback) {
      return this.on(CHANNEL_EVENTS.close, callback);
    }

    onError(callback) {
      return this.on(CHANNEL_EVENTS.error, callback);
    }

    joinRef() {
      return this.joinPush.ref;
    }

    replyEventName(ref) {
      return "chan_reply_" + ref;
    }

    isClosed() {
      return this.state === CHANNEL_STATES.closed;
    }

    isErrored() {
      return this.state === CHANNEL_STATES.errored;
    }

    isJoined() {
      return this.state === CHANNEL_STATES.joined;
    }

    isJoining() {
      return this.state === CHANNEL_STATES.joining;
    }

    isLeaving() {
      return this.state === CHANNEL_STATES.leaving;
    }

    isMember(topic, event, payload, joinRef) {
      if (this.topic !== topic) return false;
      const isLifecycle =
        event === CHANNEL_EVENTS.close ||
        event === CHANNEL_EVENTS.error ||
        event === CHANNEL_EVENTS.reply;
      if (joinRef && isLifecycle && joinRef !== this.joinRef()) {
        return false;
      }
      return true;
    }

    trigger(event, payload, ref, joinRef) {
      for (const b of this.bindings.slice()) {
        if (b.event === event) {
          b.callback(payload, ref, joinRef);
        }
      }
    }

    _canPush() {
      return this.socket.isConnected() && this.isJoined();
    }

    _sendJoin(timeoutMs) {
      this.state = CHANNEL_STATES.joining;
      this.joinPush.resend(timeoutMs);
    }

    _rejoin(timeoutMs) {
      if (this.isLeaving()) return;
      this._leaveOpenTopic();
      this._sendJoin(timeoutMs || this.timeout);
    }

    _leaveOpenTopic() {
      // Allow socket multiplexer to drop stale join_ref pushes without blocking fresh join
    }

    _flushPushBuffer() {
      const pending = this.pushBuffer.splice(0, this.pushBuffer.length);
      for (const pushEvent of pending) {
        pushEvent.send();
      }
    }

    _scheduleRejoin() {
      this._clearRejoinTimer();
      this.rejoinTimer = setTimeout(() => {
        if (this.socket.isConnected()) {
          this._rejoin();
        }
      }, jitteredBackoff(1));
    }

    _clearRejoinTimer() {
      if (this.rejoinTimer !== null) {
        clearTimeout(this.rejoinTimer);
        this.rejoinTimer = null;
      }
    }

    _cleanupTimers() {
      this._clearRejoinTimer();
      this.joinPush.cancelTimeout();
      for (const p of this.pushBuffer) {
        p.cancelTimeout();
      }
      this.pushBuffer.length = 0;
    }

    _onSocketOpen() {
      this._clearRejoinTimer();
      if (this.joinedOnce && (this.isErrored() || this.isClosed() || this.isJoining())) {
        if (!this.isLeaving()) {
          this._rejoin();
        }
      }
    }

    _onSocketError() {
      if (this.isLeaving() || this.isClosed()) return;
      this.state = CHANNEL_STATES.errored;
      this.trigger(CHANNEL_EVENTS.error, {});
    }
  }

  // ---------------------------------------------------------------------------
  // LiveView View Instance (DOM morph + phx-* delegation + hooks)
  // ---------------------------------------------------------------------------

  class LiveViewInstance {
    constructor(el, socket) {
      this.el = el;
      this.socket = socket;
      this.id = el.getAttribute("id") || "cinch-lv-" + socket.makeRef();
      if (!el.getAttribute("id")) el.setAttribute("id", this.id);
      this.topic = el.getAttribute("data-cinch-topic") || "lv:" + this.id;
      this.tree = null;
      this.components = {};
      this.hookInstances = new Map();
      this.eventHandlers = new Map();
      this.debounceTimers = new Map();
      this.throttleState = new Map();
      this.inFlightDisabled = new Set();
      this.cleanups = [];

      const session =
        el.getAttribute("data-phx-session") ||
        el.getAttribute("data-cinch-session") ||
        "";
      const staticToken =
        el.getAttribute("data-phx-static") ||
        el.getAttribute("data-cinch-static") ||
        "";
      const csrf = socket.getCsrfToken();

      this.channel = socket.channel(this.topic, () => ({
        url: globalScope.location ? globalScope.location.href : "",
        session,
        static: staticToken,
        params: Object.assign(
          {},
          typeof socket.params === "function" ? socket.params() : socket.params,
          csrf ? { _csrf_token: csrf } : {}
        ),
      }));

      this.channel.on("diff", (diff) => this.applyDiff(diff));
      this.channel.on("live_patch", (msg) => this._handleNav("patch", msg));
      this.channel.on("live_redirect", (msg) => this._handleNav("redirect", msg));

      this.channel.onError(() => {
        for (const hook of this.hookInstances.values()) {
          if (typeof hook.disconnected === "function") hook.disconnected();
        }
      });

      this._attachDelegatedListeners();
    }

    mount() {
      this._scanAndMountHooks(this.el);
      const joinPush = this.channel.join();
      joinPush.receive("ok", (resp) => {
        if (resp && resp.rendered !== undefined) {
          this.applyDiff(resp.rendered, true);
        }
        for (const hook of this.hookInstances.values()) {
          if (typeof hook.reconnected === "function") hook.reconnected();
        }
      });
      return joinPush;
    }

    destroy() {
      for (const timer of this.debounceTimers.values()) clearTimeout(timer);
      this.debounceTimers.clear();
      this.throttleState.clear();
      for (const cleanup of this.cleanups) cleanup();
      this.cleanups = [];
      for (const el of Array.from(this.hookInstances.keys())) {
        this._destroyHook(el);
      }
      if (!this.channel.isClosed()) {
        this.channel.leave();
      }
    }

    applyDiff(rawDiff, isInitial) {
      if (!rawDiff) return;
      this.tree = isInitial ? normalizeTreePayload(rawDiff) : mergeDiff(this.tree, rawDiff);
      if (isPlainObject(this.tree.c)) {
        this.components = Object.assign({}, this.components, this.tree.c);
      }
      if (typeof this.tree.title === "string" && globalScope.document) {
        globalScope.document.title = this.tree.title;
      }

      const html = renderTree(this.tree, this.components);
      const doc = this.el.ownerDocument || globalScope.document;
      const rootNode = this.el;
      const view = this;

      morphDOM(rootNode, html, {
        onMounted(node) {
          view._scanAndMountHooks(node);
        },
        onBeforeUpdate(node) {
          const hook = view.hookInstances.get(node);
          if (hook && typeof hook.beforeUpdate === "function") hook.beforeUpdate();
        },
        onUpdated(node) {
          const hook = view.hookInstances.get(node);
          if (hook && typeof hook.updated === "function") hook.updated();
        },
        onBeforeRemove(node) {
          view._destroyHooksInSubtree(node);
        },
      });

      if (doc && this.tree && Array.isArray(this.tree.e)) {
        for (const entry of this.tree.e) {
          if (Array.isArray(entry) && entry.length >= 1) {
            this._dispatchServerEvent(String(entry[0]), entry[1]);
          }
        }
      }
    }

    pushEvent(type, event, value, targetEl, cid) {
      const payload = { type, event, value: value || {} };
      if (cid !== undefined && cid !== null) {
        payload.cid = cid;
      }
      const disableText = targetEl ? getDirectiveAttr(targetEl, "disable-with") : null;
      if (disableText !== null && targetEl) {
        this._setDisabledWith(targetEl, disableText);
      }
      const push = this.channel.push("event", payload);
      const restore = () => {
        if (targetEl && disableText !== null) {
          this._clearDisabledWith(targetEl);
        }
      };
      push
        .receive("ok", (resp) => {
          restore();
          if (resp && resp.diff) {
            this.applyDiff(resp.diff, false);
          }
        })
        .receive("error", restore)
        .receive("timeout", restore);
      return push;
    }

    _attachDelegatedListeners() {
      const root = this.el;
      const add = (target, type, handler, opts) => {
        target.addEventListener(type, handler, opts);
        this.cleanups.push(() => target.removeEventListener(type, handler, opts));
      };

      add(root, "click", (e) => {
        const target = this._closestBinding(e.target, "click");
        if (target) {
          e.preventDefault();
          const ev = getDirectiveAttr(target, "click");
          const val = extractPhxValues(target);
          this._dispatchWithRateLimit(target, "click", () => {
            this.pushEvent("click", ev, val, target, this._resolveCid(target));
          });
          return;
        }
        const link = e.target && e.target.closest ? e.target.closest("[data-phx-link], [data-cinch-link]") : null;
        if (link && root.contains(link)) {
          const kind = link.getAttribute("data-phx-link") || link.getAttribute("data-cinch-link");
          const href = link.getAttribute("href");
          if (href && (kind === "patch" || kind === "redirect")) {
            e.preventDefault();
            this.channel.push(kind === "patch" ? "live_patch" : "live_redirect", { to: href });
          }
        }
      });

      add(root, "input", (e) => {
        const field = e.target;
        if (field && field.setAttribute && (field.tagName === "INPUT" || field.tagName === "TEXTAREA")) {
          field.setAttribute("data-cinch-dirty", "1");
        }
        this._handleChangeOrInput(e, false);
      });

      add(root, "change", (e) => {
        this._handleChangeOrInput(e, false);
      });

      add(root, "submit", (e) => {
        const form = this._closestBinding(e.target, "submit");
        if (!form) return;
        e.preventDefault();
        // Flush any pending debounced phx-change on fields inside this form
        this._flushDebouncesForForm(form);
        const ev = getDirectiveAttr(form, "submit");
        const submitter = e.submitter || null;
        const formData = serializeForm(form, submitter, null);
        const values = Object.assign(extractPhxValues(form), formData);
        const btn = submitter || form.querySelector("[type=submit]");
        this.pushEvent("submit", ev, values, btn || form, this._resolveCid(form));
      });

      add(root, "focusout", (e) => {
        const field = e.target;
        if (field && field.removeAttribute) {
          field.removeAttribute("data-cinch-dirty");
        }
        // Flush blur-debounced change event if configured (`phx-debounce="blur"`)
        if (field && getDirectiveAttr(field, "debounce") === "blur") {
          this._handleChangeOrInput(e, true);
        }
        const blurTarget = this._closestBinding(e.target, "blur");
        if (blurTarget) {
          const ev = getDirectiveAttr(blurTarget, "blur");
          const val = extractPhxValues(blurTarget);
          if (blurTarget.value !== undefined) val.value = blurTarget.value;
          this.pushEvent("blur", ev, val, blurTarget, this._resolveCid(blurTarget));
        }
      });

      add(root, "focusin", (e) => {
        const focusTarget = this._closestBinding(e.target, "focus");
        if (focusTarget) {
          const ev = getDirectiveAttr(focusTarget, "focus");
          const val = extractPhxValues(focusTarget);
          if (focusTarget.value !== undefined) val.value = focusTarget.value;
          this.pushEvent("focus", ev, val, focusTarget, this._resolveCid(focusTarget));
        }
      });

      for (const kEv of ["keydown", "keyup"]) {
        add(root, kEv, (e) => {
          const target = this._closestBinding(e.target, kEv);
          if (!target) return;
          const filterKey = getDirectiveAttr(target, "key");
          if (filterKey && e.key !== filterKey) return;
          const ev = getDirectiveAttr(target, kEv);
          const val = Object.assign(extractPhxValues(target), { key: e.key, code: e.code });
          this._dispatchWithRateLimit(target, kEv, () => {
            this.pushEvent(kEv, ev, val, target, this._resolveCid(target));
          });
        });
      }

      // Window-level directives (`phx-window-keydown`, `phx-window-keyup`, `phx-window-focus`, `phx-window-blur`)
      if (globalScope.addEventListener) {
        for (const wEv of ["keydown", "keyup"]) {
          add(globalScope, wEv, (e) => {
            const attr = "window-" + wEv;
            const els = root.querySelectorAll("[phx-" + attr + "], [data-cinch-" + attr + "]");
            for (const el of els) {
              const filterKey = getDirectiveAttr(el, "key");
              if (filterKey && e.key !== filterKey) continue;
              const ev = getDirectiveAttr(el, attr);
              const val = Object.assign(extractPhxValues(el), { key: e.key, code: e.code });
              this.pushEvent(attr, ev, val, el, this._resolveCid(el));
            }
          });
        }
      }
    }

    _handleChangeOrInput(e, isBlurFlush) {
      const target = e.target;
      if (!target) return;
      const debounceMode = getDirectiveAttr(target, "debounce");
      if (debounceMode === "blur" && !isBlurFlush) return;

      const bound = this._closestBinding(target, "change");
      if (!bound) return;

      const ev = getDirectiveAttr(bound, "change");
      const form = bound.tagName === "FORM" ? bound : target.form;
      const targetName = target.getAttribute ? target.getAttribute("name") : null;
      const payload = form
        ? Object.assign(extractPhxValues(bound), serializeForm(form, null, targetName))
        : Object.assign(extractPhxValues(bound), {
            value: target.type === "checkbox" ? target.checked : target.value,
          });

      if (isBlurFlush) {
        this.pushEvent("change", ev, payload, bound, this._resolveCid(bound));
        return;
      }

      this._dispatchWithRateLimit(target, "change", () => {
        this.pushEvent("change", ev, payload, bound, this._resolveCid(bound));
      });
    }

    _dispatchWithRateLimit(el, kind, fn) {
      const debounceAttr = getDirectiveAttr(el, "debounce");
      const throttleAttr = getDirectiveAttr(el, "throttle");
      const key = el;

      if (debounceAttr && debounceAttr !== "blur") {
        const ms = Math.max(0, parseInt(debounceAttr, 10) || 0);
        if (this.debounceTimers.has(key)) {
          clearTimeout(this.debounceTimers.get(key));
        }
        const timer = setTimeout(() => {
          this.debounceTimers.delete(key);
          fn();
        }, ms);
        this.debounceTimers.set(key, timer);
        return;
      }

      if (throttleAttr) {
        const ms = Math.max(0, parseInt(throttleAttr, 10) || 0);
        const now = Date.now();
        const prev = this.throttleState.get(key) || 0;
        if (now - prev >= ms) {
          this.throttleState.set(key, now);
          fn();
        }
        return;
      }

      fn();
    }

    _flushDebouncesForForm(form) {
      for (const [el, timer] of Array.from(this.debounceTimers.entries())) {
        if (form.contains(el)) {
          clearTimeout(timer);
          this.debounceTimers.delete(el);
        }
      }
    }

    _closestBinding(startEl, eventName) {
      let cur = startEl;
      while (cur && cur !== this.el.parentNode) {
        if (cur.nodeType === 1 && getDirectiveAttr(cur, eventName) !== null) {
          return cur;
        }
        cur = cur.parentNode;
      }
      return null;
    }

    _resolveCid(el) {
      const target = getDirectiveAttr(el, "target");
      if (target && /^\d+$/.test(target)) return Number(target);
      const compEl = el.closest ? el.closest("[data-phx-component], [data-cinch-component]") : null;
      if (compEl) {
        const raw =
          compEl.getAttribute("data-phx-component") ||
          compEl.getAttribute("data-cinch-component");
        if (raw && /^\d+$/.test(raw)) return Number(raw);
      }
      return undefined;
    }

    _setDisabledWith(el, text) {
      if (this.inFlightDisabled.has(el)) return;
      this.inFlightDisabled.add(el);
      el.setAttribute("data-phx-disabled", "1");
      if ("disabled" in el) el.disabled = true;
      if (el.tagName === "INPUT") {
        el.setAttribute("data-phx-orig-val", el.value);
        el.value = text;
      } else {
        el.setAttribute("data-phx-orig-text", el.textContent);
        el.textContent = text;
      }
    }

    _clearDisabledWith(el) {
      if (!this.inFlightDisabled.has(el)) return;
      this.inFlightDisabled.delete(el);
      el.removeAttribute("data-phx-disabled");
      if ("disabled" in el) el.disabled = false;
      if (el.hasAttribute("data-phx-orig-val")) {
        el.value = el.getAttribute("data-phx-orig-val");
        el.removeAttribute("data-phx-orig-val");
      }
      if (el.hasAttribute("data-phx-orig-text")) {
        el.textContent = el.getAttribute("data-phx-orig-text");
        el.removeAttribute("data-phx-orig-text");
      }
    }

    _scanAndMountHooks(node) {
      if (!node || node.nodeType !== 1) return;
      const visit = (el) => {
        const hookName = getDirectiveAttr(el, "hook");
        if (hookName && !this.hookInstances.has(el)) {
          const def = this.socket.hooks && this.socket.hooks[hookName];
          if (def) {
            const view = this;
            const instance = Object.create(def);
            instance.el = el;
            instance.pushEvent = (ev, payload, cb) => {
              const p = view.pushEvent("hook", ev, payload, null, view._resolveCid(el));
              if (typeof cb === "function") p.receive("ok", cb);
              return p;
            };
            instance.handleEvent = (ev, cb) => {
              if (!view.eventHandlers.has(ev)) view.eventHandlers.set(ev, new Set());
              view.eventHandlers.get(ev).add(cb);
            };
            this.hookInstances.set(el, instance);
            if (typeof instance.mounted === "function") instance.mounted();
          }
        }
        for (const child of el.children || []) {
          visit(child);
        }
      };
      visit(node);
    }

    _destroyHooksInSubtree(node) {
      if (!node || node.nodeType !== 1) return;
      this._destroyHook(node);
      if (node.querySelectorAll) {
        const descendants = node.querySelectorAll("[phx-hook], [data-cinch-hook]");
        for (const el of descendants) {
          this._destroyHook(el);
        }
      }
    }

    _destroyHook(el) {
      const hook = this.hookInstances.get(el);
      if (!hook) return;
      this.hookInstances.delete(el);
      if (typeof hook.destroyed === "function") hook.destroyed();
    }

    _dispatchServerEvent(name, payload) {
      const listeners = this.eventHandlers.get(name);
      if (listeners) {
        for (const fn of listeners) fn(payload);
      }
      if (typeof globalScope.CustomEvent === "function" && this.el.dispatchEvent) {
        this.el.dispatchEvent(new globalScope.CustomEvent("cinch:" + name, { detail: payload }));
      }
    }

    _handleNav(kind, msg) {
      if (!msg || !msg.to) return;
      if (kind === "redirect" && globalScope.location) {
        globalScope.location.assign(msg.to);
      } else if (kind === "patch" && globalScope.history && globalScope.history.pushState) {
        globalScope.history.pushState({}, "", msg.to);
      }
    }
  }

  // ---------------------------------------------------------------------------
  // CinchLiveSocket
  // ---------------------------------------------------------------------------

  class CinchLiveSocket {
    constructor(endPoint, opts) {
      const options = opts || {};
      this.endPoint = endPoint || "/live";
      this.transport = options.transport || globalScope.WebSocket;
      this.params = options.params || {};
      this.hooks = options.hooks || {};
      this.heartbeatIntervalMs = options.heartbeatIntervalMs || DEFAULT_HEARTBEAT_MS;
      this.timeoutMs = options.timeoutMs || DEFAULT_TIMEOUT_MS;
      this.reconnectAfterMs = options.reconnectAfterMs || jitteredBackoff;
      this.logger = options.logger || null;

      this.conn = null;
      this.channels = [];
      this.views = new Map();
      this.sendBuffer = [];
      this.ref = 0;
      this.reconnectTries = 0;
      this.reconnectTimer = null;
      this.heartbeatTimer = null;
      this.pendingHeartbeatRef = null;
      this.stateChangeCallbacks = { open: [], close: [], error: [], message: [] };
      this.manualClose = false;
      this._boundOnline = null;
      this._boundVisibility = null;
    }

    connect() {
      if (this.conn) return;
      if (typeof this.transport !== "function") {
        throw new Error("CinchLiveSocket: WebSocket transport is unavailable");
      }
      this.manualClose = false;
      const url = resolveSocketUrl(this.endPoint, this.params);
      this.conn = new this.transport(url);

      this.conn.onopen = () => {
        this.reconnectTries = 0;
        this._clearReconnectTimer();
        this._startHeartbeat();
        this._flushSendBuffer();
        for (const ch of this.channels) ch._onSocketOpen();
        for (const cb of this.stateChangeCallbacks.open) cb();
      };

      this.conn.onclose = (event) => {
        this._stopHeartbeat();
        this.conn = null;
        for (const ch of this.channels) {
          if (!ch.isClosed() && !ch.isLeaving()) {
            ch.trigger(CHANNEL_EVENTS.error, {});
          }
        }
        for (const cb of this.stateChangeCallbacks.close) cb(event);
        if (!this.manualClose) {
          this._scheduleReconnect();
        }
      };

      this.conn.onerror = (err) => {
        for (const ch of this.channels) ch._onSocketError();
        for (const cb of this.stateChangeCallbacks.error) cb(err);
      };

      this.conn.onmessage = (event) => {
        this._onMessage(event.data);
      };

      this._attachBrowserListeners();
      this.mountAll();
    }

    disconnect(callback, code, reason) {
      this.manualClose = true;
      this._clearReconnectTimer();
      this._stopHeartbeat();
      this._detachBrowserListeners();
      for (const view of this.views.values()) view.destroy();
      this.views.clear();
      for (const ch of this.channels.slice()) ch._cleanupTimers();
      if (this.conn) {
        const prev = this.conn;
        this.conn = null;
        prev.onclose = () => {
          if (typeof callback === "function") callback();
        };
        prev.close(code || 1000, reason || "client disconnect");
      } else if (typeof callback === "function") {
        callback();
      }
    }

    isConnected() {
      return this.conn !== null && this.conn.readyState === 1;
    }

    makeRef() {
      this.ref = (this.ref + 1) >>> 0;
      if (this.ref === 0) this.ref = 1;
      return String(this.ref);
    }

    channel(topic, params) {
      const chan = new CinchChannel(topic, params, this);
      this.channels.push(chan);
      return chan;
    }

    mount(el) {
      if (!el || this.views.has(el)) return this.views.get(el) || null;
      const view = new LiveViewInstance(el, this);
      this.views.set(el, view);
      view.mount();
      return view;
    }

    mountAll(root) {
      const doc = root || globalScope.document;
      if (!doc || typeof doc.querySelectorAll !== "function") return [];
      const nodes = doc.querySelectorAll("[data-phx-main], [data-cinch-live]");
      const mounted = [];
      for (const el of nodes) {
        mounted.push(this.mount(el));
      }
      return mounted;
    }

    push(msg) {
      const frame = encodeWireFrame(
        msg.joinRef === undefined ? null : msg.joinRef,
        msg.ref === undefined ? null : msg.ref,
        msg.topic,
        msg.event,
        msg.payload
      );
      if (this.isConnected()) {
        this.conn.send(frame);
      } else {
        this.sendBuffer.push(frame);
      }
    }

    onOpen(cb) {
      this.stateChangeCallbacks.open.push(cb);
    }

    onClose(cb) {
      this.stateChangeCallbacks.close.push(cb);
    }

    onError(cb) {
      this.stateChangeCallbacks.error.push(cb);
    }

    onMessage(cb) {
      this.stateChangeCallbacks.message.push(cb);
    }

    getCsrfToken() {
      const doc = globalScope.document;
      if (!doc || typeof doc.querySelector !== "function") return null;
      const meta = doc.querySelector('meta[name="csrf-token"]');
      return meta ? meta.getAttribute("content") : null;
    }

    _removeChannel(channel) {
      this.channels = this.channels.filter((c) => c !== channel);
    }

    _onMessage(rawData) {
      let frame;
      try {
        frame = decodeWireFrame(rawData);
      } catch (err) {
        if (this.logger) this.logger("decode_error", err);
        return;
      }
      const { joinRef, ref, topic, event, payload } = frame;
      if (ref && ref === this.pendingHeartbeatRef) {
        this.pendingHeartbeatRef = null;
      }
      for (const ch of this.channels.slice()) {
        if (ch.isMember(topic, event, payload, joinRef)) {
          ch.trigger(event, payload, ref, joinRef);
        }
      }
      for (const cb of this.stateChangeCallbacks.message) {
        cb(frame);
      }
    }

    _flushSendBuffer() {
      if (!this.isConnected()) return;
      const frames = this.sendBuffer.splice(0, this.sendBuffer.length);
      for (const frame of frames) {
        this.conn.send(frame);
      }
    }

    _startHeartbeat() {
      this._stopHeartbeat();
      this.pendingHeartbeatRef = null;
      this.heartbeatTimer = setInterval(() => {
        if (!this.isConnected()) return;
        if (this.pendingHeartbeatRef !== null) {
          this.pendingHeartbeatRef = null;
          if (this.conn) this.conn.close(4000, "heartbeat timeout");
          return;
        }
        this.pendingHeartbeatRef = this.makeRef();
        this.push({
          joinRef: null,
          ref: this.pendingHeartbeatRef,
          topic: "phoenix",
          event: "heartbeat",
          payload: {},
        });
      }, this.heartbeatIntervalMs);
    }

    _stopHeartbeat() {
      if (this.heartbeatTimer !== null) {
        clearInterval(this.heartbeatTimer);
        this.heartbeatTimer = null;
      }
    }

    _scheduleReconnect() {
      this._clearReconnectTimer();
      this.reconnectTries += 1;
      const delay = this.reconnectAfterMs(this.reconnectTries);
      this.reconnectTimer = setTimeout(() => {
        this.reconnectTimer = null;
        if (!this.manualClose && !this.conn) {
          this.connect();
        }
      }, delay);
    }

    _clearReconnectTimer() {
      if (this.reconnectTimer !== null) {
        clearTimeout(this.reconnectTimer);
        this.reconnectTimer = null;
      }
    }

    _attachBrowserListeners() {
      if (!globalScope.addEventListener || this._boundOnline) return;
      this._boundOnline = () => {
        if (!this.manualClose && !this.conn) {
          this.reconnectTries = 0;
          this.connect();
        }
      };
      this._boundVisibility = () => {
        const doc = globalScope.document;
        if (doc && doc.visibilityState === "visible" && !this.manualClose && !this.conn) {
          this.reconnectTries = 0;
          this.connect();
        }
      };
      globalScope.addEventListener("online", this._boundOnline);
      if (globalScope.document && globalScope.document.addEventListener) {
        globalScope.document.addEventListener("visibilitychange", this._boundVisibility);
      }
    }

    _detachBrowserListeners() {
      if (this._boundOnline && globalScope.removeEventListener) {
        globalScope.removeEventListener("online", this._boundOnline);
      }
      if (
        this._boundVisibility &&
        globalScope.document &&
        globalScope.document.removeEventListener
      ) {
        globalScope.document.removeEventListener("visibilitychange", this._boundVisibility);
      }
      this._boundOnline = null;
      this._boundVisibility = null;
    }
  }

  const exportsObj = {
    CinchLiveSocket,
    CinchChannel,
    CinchPush,
    LiveViewInstance,
    CHANNEL_STATES,
    CHANNEL_EVENTS,
    PHX_EVENT_ATTRS,
    encodeWireFrame,
    decodeWireFrame,
    normalizeTreePayload,
    mergeDiff,
    renderTree,
    morphDOM,
    serializeForm,
  };

  globalScope.CinchLiveSocket = CinchLiveSocket;
  globalScope.CinchChannel = CinchChannel;
  globalScope.CinchLive = exportsObj;

  if (typeof module === "object" && module !== null && typeof module.exports === "object") {
    module.exports = exportsObj;
  }

  // Optional zero-config auto-bootstrap when loaded via `<script defer data-auto-connect>`
  if (globalScope.document && typeof globalScope.document.addEventListener === "function") {
    const cur = globalScope.document.currentScript;
    if (cur && cur.hasAttribute && cur.hasAttribute("data-auto-connect")) {
      const endpoint = cur.getAttribute("data-endpoint") || "/live";
      const boot = () => {
        const sock = new CinchLiveSocket(endpoint);
        sock.connect();
        globalScope.cinchLiveSocket = sock;
      };
      if (globalScope.document.readyState === "loading") {
        globalScope.document.addEventListener("DOMContentLoaded", boot, { once: true });
      } else {
        boot();
      }
    }
  }
})(typeof globalThis !== "undefined" ? globalThis : window);
