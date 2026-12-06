// Chrome's extension APIs, for Search's replicas, which have no extension
// engine of their own. Search runs extensions on Apple's WKWebExtension;
// WebKitGTK has none, so this file is the page half of one, written once and
// used in two places:
// - in every page, before the page's own scripts, for content scripts. The
//   browser hands in window.__searchExtSetup and window.__searchExtScripts,
//   with each content script's code as a function, so a page's CSP never
//   stops it (it is injected, not evaluated);
// - in an extension's own pages (background, popup, options), served from
//   its folder.
// The browser keeps the rest (storage, tabs, where messages go) and answers
// through window.__searchExt.deliver. What isn't carried is listed in SPEC.md.
//
// Where the engine has script worlds (WebKitGTK: both ports on Linux) content
// scripts and this file run in the extensions' own world, apart from the
// page's. Elsewhere (wry on macOS and Windows) they share the page's world,
// so everything this needs is taken before the page runs, and every packet
// carries a per-launch token that only these closures know.
//
// ponytail: answers are evaluated in a tab's top frame only, so a content
// script in a subframe runs but its calls to the browser are never answered.
// Give each frame its own reply path (WebKit's replying message handlers)
// when an extension needs that.
(function () {
  'use strict';
  if (window.__searchExt) return;
  var setup = window.__searchExtSetup;
  var scripts = window.__searchExtScripts || [];
  try { delete window.__searchExtSetup; delete window.__searchExtScripts; } catch (e) {}
  if (!setup) return;

  // Taken now, before anything else on the page can change them.
  var stringify = JSON.stringify, parse = JSON.parse, define = Object.defineProperty, freeze = Object.freeze;
  var setTimer = window.setTimeout.bind(window), clearTimer = window.clearTimeout.bind(window);
  var handlers = window.webkit && window.webkit.messageHandlers;
  var own = handlers && handlers.searchExt; // search-v's handler
  var channel = (handlers && handlers.ipc) || (window.chrome && window.chrome.webview) || null; // wry's
  var raw = own ? own.postMessage.bind(own) : channel ? channel.postMessage.bind(channel) : null;
  function post(packet) {
    packet.token = setup.token;
    // An extension's own page says which it is: chrome.runtime.MessageSender's url.
    if (setup.kind && setup.kind !== 'page') packet.url = location.href;
    var m = stringify(packet);
    if (!raw) return;
    if (own) raw(m); else raw(stringify({ h: 'searchExt', m: m }));
  }

  var kind = setup.kind || 'page';
  var exts = {};
  (setup.exts || []).forEach(function (x) { exts[x.id] = x; });
  var n = 0, waiting = {}, apis = {}, ports = {}, alarms = {};
  var context = kind + '-' + Math.random().toString(36).slice(2);

  function event() {
    var ls = [];
    return {
      addListener: function (f) { if (typeof f === 'function' && ls.indexOf(f) < 0) ls.push(f); },
      removeListener: function (f) { var i = ls.indexOf(f); if (i >= 0) ls.splice(i, 1); },
      hasListener: function (f) { return ls.indexOf(f) >= 0; },
      hasListeners: function () { return ls.length > 0; },
      _fire: function () {
        var args = arguments, out = [];
        ls.slice().forEach(function (f) {
          try { out.push(f.apply(null, args)); } catch (e) { console.error(e); }
        });
        return out;
      }
    };
  }

  // A call to the browser: a promise, or the callback Chrome's older style passes.
  function call(ext, op, args, cb) {
    // Numbered per context, so an answer meant for another frame's call is never taken for this one's.
    var id = context + '#' + (++n);
    var p = new Promise(function (resolve, reject) {
      waiting[id] = { resolve: resolve, reject: reject, cb: cb, ext: ext };
    });
    var packet = { ext: ext, op: op, n: id, from: context };
    for (var k in args) packet[k] = args[k];
    post(packet);
    if (cb) { p.catch(function () {}); return undefined; }
    return p;
  }

  function done(ext, value, cb, error) {
    if (cb) {
      setTimer(function () {
        var api = apis[ext];
        if (error && api) api.runtime.lastError = { message: error };
        try { cb(value); } finally { if (api) api.runtime.lastError = undefined; }
      }, 0);
      return undefined;
    }
    return error ? Promise.reject(new Error(error)) : Promise.resolve(value);
  }

  function answer(pk) {
    var w = waiting[pk.n];
    if (!w) return;
    delete waiting[pk.n];
    var value = pk.none ? undefined : pk.value;
    if (w.cb) {
      var api = apis[w.ext];
      if (pk.error && api) api.runtime.lastError = { message: pk.error };
      try { w.cb(value); } finally { if (api) api.runtime.lastError = undefined; }
    } else if (pk.error) w.reject(new Error(pk.error));
    else w.resolve(value);
  }

  // chrome.i18n's messages: the extension's default locale, as the browser read it.
  function message(x, name, subs) {
    if (name === '@@extension_id') return x.id;
    if (name === '@@ui_locale') return (x.lang || 'en').replace('-', '_');
    if (name === '@@bidi_dir') return 'ltr';
    var m = (x.messages || {})[String(name).toLowerCase()];
    if (!m) return '';
    subs = subs === undefined || subs === null ? [] : [].concat(subs);
    var holders = {};
    for (var k in (m.placeholders || {})) holders[k.toLowerCase()] = m.placeholders[k].content || '';
    var text = String(m.message || '').replace(/\$([a-zA-Z0-9_@]+)\$/g, function (all, h) {
      return h.toLowerCase() in holders ? holders[h.toLowerCase()] : all;
    });
    return text.replace(/\$(\d)/g, function (all, d) { return subs[d - 1] === undefined ? '' : String(subs[d - 1]); }).replace(/\$\$/g, '$');
  }

  function storageArea(ext, name) {
    return {
      get: function (keys, cb) {
        if (typeof keys === 'function') { cb = keys; keys = null; }
        return call(ext, 'storage.get', { area: name, keys: keys === undefined ? null : keys }, cb);
      },
      set: function (items, cb) { return call(ext, 'storage.set', { area: name, items: items || {} }, cb); },
      remove: function (keys, cb) { return call(ext, 'storage.remove', { area: name, keys: [].concat(keys) }, cb); },
      clear: function (cb) { return call(ext, 'storage.clear', { area: name }, cb); },
      getBytesInUse: function (keys, cb) {
        if (typeof keys === 'function') cb = keys;
        return call(ext, 'storage.bytes', { area: name }, cb);
      },
      getKeys: function (cb) { return call(ext, 'storage.keys', { area: name }, cb); },
      setAccessLevel: function (o, cb) { return done(ext, undefined, cb); },
      onChanged: event(),
      QUOTA_BYTES: 10485760
    };
  }

  // sendMessage(extensionId?, message, options?, callback?)
  function sendArgs(args) {
    args = [].slice.call(args);
    var cb = typeof args[args.length - 1] === 'function' ? args.pop() : undefined;
    if (args.length >= 2 && (args[0] === null || args[0] === undefined || (typeof args[0] === 'string' && /^[a-p]{32}$/.test(args[0])))) args.shift();
    return { msg: args[0], cb: cb };
  }

  function makePort(ext, id, name, sender) {
    var p = {
      name: name || '',
      sender: sender,
      onMessage: event(),
      onDisconnect: event(),
      postMessage: function (m) {
        if (!ports[id]) throw new Error('Attempting to use a disconnected port object');
        post({ ext: ext, op: 'port.post', port: id, msg: m === undefined ? null : m });
      },
      disconnect: function () {
        if (!ports[id]) return;
        delete ports[id];
        post({ ext: ext, op: 'port.close', port: id });
      }
    };
    ports[id] = { port: p, ext: ext };
    return p;
  }

  function stub(ext) { return function () { var cb = [].slice.call(arguments).filter(function (a) { return typeof a === 'function'; })[0]; return done(ext, undefined, cb); }; }

  function makeChrome(ext) {
    var x = exts[ext] || { id: ext, manifest: {}, messages: {} };
    var page = kind === 'page';
    var c = {};
    var rt = c.runtime = {
      id: ext,
      lastError: undefined,
      getURL: function (p) { return x.base + String(p || '').replace(/^\//, ''); },
      getManifest: function () { return parse(stringify(x.manifest || {})); },
      sendMessage: function () {
        var a = sendArgs(arguments);
        return call(ext, 'send', { msg: a.msg === undefined ? null : a.msg }, a.cb);
      },
      connect: function (a, b) {
        var info = (typeof a === 'string' ? b : a) || {};
        var id = context + '-port-' + (++n);
        var p = makePort(ext, id, info.name, undefined);
        post({ ext: ext, op: 'connect', port: id, name: info.name || '', from: context });
        return p;
      },
      // A manager's desktop app, through the host it registered with Chrome (or with this browser).
      connectNative: function (name) {
        var id = context + '-native-' + (++n);
        var p = makePort(ext, id, name, undefined);
        post({ ext: ext, op: 'native.connect', port: id, name: String(name), from: context });
        return p;
      },
      sendNativeMessage: function (name, msg, cb) {
        return call(ext, 'native.send', { name: String(name), msg: msg === undefined ? null : msg }, cb);
      },
      onMessage: event(), onConnect: event(), onInstalled: event(), onStartup: event(), onSuspend: event(),
      onUpdateAvailable: event(), onMessageExternal: event(), onConnectExternal: event(), onRestartRequired: event(),
      getPlatformInfo: function (cb) { return done(ext, { os: setup.os || 'linux', arch: 'x86-64', nacl_arch: 'x86-64' }, cb); },
      setUninstallURL: stub(ext),
      requestUpdateCheck: function (cb) { return done(ext, { status: 'no_update' }, cb); },
      openOptionsPage: function (cb) { return call(ext, 'runtime.options', {}, cb); },
      reload: function () { post({ ext: ext, op: 'runtime.reload' }); },
      getContexts: function (f, cb) { return done(ext, [], cb); }
    };
    c.storage = { local: storageArea(ext, 'local'), sync: storageArea(ext, 'sync'), session: storageArea(ext, 'session'), managed: storageArea(ext, 'managed'), onChanged: event() };
    c.i18n = {
      getMessage: function (name, subs) { return message(x, name, subs); },
      getUILanguage: function () { return x.lang || 'en'; },
      getAcceptLanguages: function (cb) { return done(ext, [x.lang || 'en'], cb); },
      detectLanguage: function (t, cb) { return done(ext, { isReliable: false, languages: [] }, cb); }
    };
    c.extension = {
      getURL: rt.getURL,
      inIncognitoContext: false,
      getBackgroundPage: function () { return null; },
      isAllowedIncognitoAccess: function (cb) { return done(ext, false, cb); },
      isAllowedFileSchemeAccess: function (cb) { return done(ext, false, cb); }
    };
    if (page) return c;

    // An extension's own pages: what only they may ask for.
    var tabsEv = { onUpdated: event(), onActivated: event(), onRemoved: event(), onCreated: event(), onReplaced: event(), onHighlighted: event(), onMoved: event(), onAttached: event(), onDetached: event() };
    c.tabs = Object.assign(tabsEv, {
      TAB_ID_NONE: -1,
      query: function (info, cb) { return call(ext, 'tabs.query', { info: info || {} }, cb); },
      get: function (id, cb) { return call(ext, 'tabs.get', { tab: id }, cb); },
      getCurrent: function (cb) { return done(ext, undefined, cb); },
      create: function (props, cb) { return call(ext, 'tabs.create', { props: props || {} }, cb); },
      update: function (id, props, cb) {
        if (typeof id === 'object' && id !== null) { cb = props; props = id; id = null; }
        return call(ext, 'tabs.update', { tab: id, props: props || {} }, cb);
      },
      remove: function (ids, cb) { return call(ext, 'tabs.remove', { tabs: [].concat(ids) }, cb); },
      reload: function (id, props, cb) {
        if (typeof id === 'function') { cb = id; id = null; }
        if (typeof props === 'function') cb = props;
        return call(ext, 'tabs.reload', { tab: typeof id === 'number' ? id : null }, cb);
      },
      sendMessage: function (tab, msg, opts, cb) {
        if (typeof opts === 'function') cb = opts;
        return call(ext, 'tabs.send', { tab: tab, msg: msg === undefined ? null : msg }, cb);
      },
      connect: function (tab, info) {
        var id = context + '-port-' + (++n);
        var p = makePort(ext, id, (info || {}).name, undefined);
        post({ ext: ext, op: 'connect', port: id, name: (info || {}).name || '', tab: tab, from: context });
        return p;
      },
      captureVisibleTab: function () { var cb = arguments[arguments.length - 1]; return done(ext, undefined, typeof cb === 'function' ? cb : null, 'Not supported in this browser'); },
      detectLanguage: function (t, cb) { if (typeof t === 'function') cb = t; return done(ext, 'und', cb); },
      setZoom: stub(ext), getZoom: function (t, cb) { if (typeof t === 'function') cb = t; return done(ext, 1, cb); }
    });
    var win = { id: 1, focused: true, top: 0, left: 0, width: window.screen.width, height: window.screen.height, incognito: false, type: 'normal', state: 'normal', alwaysOnTop: false };
    c.windows = {
      WINDOW_ID_NONE: -1, WINDOW_ID_CURRENT: -2,
      get: function (id, o, cb) { cb = [o, cb].filter(function (f) { return typeof f === 'function'; })[0]; return done(ext, win, cb); },
      getCurrent: function (o, cb) { if (typeof o === 'function') cb = o; return done(ext, win, cb); },
      getLastFocused: function (o, cb) { if (typeof o === 'function') cb = o; return done(ext, win, cb); },
      getAll: function (o, cb) { if (typeof o === 'function') cb = o; return done(ext, [win], cb); },
      create: function (props, cb) {
        var url = props && [].concat(props.url || [])[0];
        if (url) call(ext, 'tabs.create', { props: { url: url } });
        return done(ext, win, cb);
      },
      update: function (id, props, cb) { return done(ext, win, cb); },
      remove: stub(ext),
      onFocusChanged: event(), onCreated: event(), onRemoved: event(), onBoundsChanged: event()
    };
    var action = {
      setBadgeText: function (d, cb) { return call(ext, 'action.set', { what: 'badge', value: (d || {}).text || '' }, cb); },
      getBadgeText: function (d, cb) { return call(ext, 'action.get', { what: 'badge' }, cb); },
      setBadgeBackgroundColor: function (d, cb) { return call(ext, 'action.set', { what: 'colour', value: stringify((d || {}).color || '') }, cb); },
      getBadgeBackgroundColor: function (d, cb) { return done(ext, [0, 0, 0, 255], cb); },
      setBadgeTextColor: stub(ext),
      setTitle: function (d, cb) { return call(ext, 'action.set', { what: 'title', value: (d || {}).title || '' }, cb); },
      getTitle: function (d, cb) { return call(ext, 'action.get', { what: 'title' }, cb); },
      setIcon: function (d, cb) {
        var p = (d || {}).path;
        if (p && typeof p === 'object') { var sizes = Object.keys(p).sort(function (a, b) { return b - a; }); p = p[sizes[0]]; }
        // A path is relative to the page that gives it ("../icons/on.png" from ui/popup/).
        if (typeof p === 'string') { try { p = new URL(p, location.href).pathname; } catch (e) {} }
        if (typeof p === 'string') return call(ext, 'action.set', { what: 'icon', value: p }, cb);
        return done(ext, undefined, cb);
      },
      setPopup: function (d, cb) { return call(ext, 'action.set', { what: 'popup', value: (d || {}).popup || '' }, cb); },
      getPopup: function (d, cb) { return call(ext, 'action.get', { what: 'popup' }, cb); },
      enable: stub(ext), disable: stub(ext),
      isEnabled: function (t, cb) { if (typeof t === 'function') cb = t; return done(ext, true, cb); },
      openPopup: function (o, cb) { if (typeof o === 'function') cb = o; return call(ext, 'action.open', {}, cb); },
      getUserSettings: function (cb) { return done(ext, { isOnToolbar: true }, cb); },
      onClicked: event(), onUserSettingsChanged: event()
    };
    c.action = action;
    c.browserAction = action;
    c.pageAction = Object.assign({}, action, { show: stub(ext), hide: stub(ext) });
    c.scripting = {
      ExecutionWorld: { ISOLATED: 'ISOLATED', MAIN: 'MAIN' },
      executeScript: function (d, cb) {
        d = d || {};
        var t = d.target || {};
        return call(ext, 'scripting.run', {
          tab: t.tabId, func: d.func ? String(d.func) : (d.function ? String(d.function) : null),
          args: d.args || [], files: d.files || []
        }, cb);
      },
      insertCSS: function (d, cb) {
        d = d || {};
        return call(ext, 'scripting.css', { tab: (d.target || {}).tabId, css: d.css || '', files: d.files || [] }, cb);
      },
      removeCSS: stub(ext),
      registerContentScripts: stub(ext), unregisterContentScripts: stub(ext), updateContentScripts: stub(ext),
      getRegisteredContentScripts: function (f, cb) { if (typeof f === 'function') cb = f; return done(ext, [], cb); }
    };
    // chrome.privacy: every setting reads as off and this extension's to control. The ones a
    // password manager turns off (the browser's own password saving and autofill) are off here
    // already whenever an extension keeps passwords.
    var setting = function () {
      return {
        get: function (d, cb) { return done(ext, { value: false, levelOfControl: 'controllable_by_this_extension' }, typeof d === 'function' ? d : cb); },
        set: stub(ext), clear: stub(ext), onChange: event()
      };
    };
    c.privacy = {
      services: { passwordSavingEnabled: setting(), autofillEnabled: setting(), autofillAddressEnabled: setting(), autofillCreditCardEnabled: setting() },
      network: { networkPredictionEnabled: setting(), webRTCIPHandlingPolicy: setting() },
      websites: { thirdPartyCookiesAllowed: setting(), hyperlinkAuditingEnabled: setting() }
    };
    c.alarms = {
      create: function (name, info) {
        if (typeof name === 'object') { info = name; name = ''; }
        name = name || '';
        info = info || {};
        if (alarms[name]) clearTimer(alarms[name].timer);
        var period = info.periodInMinutes;
        var when = info.when || Date.now() + (info.delayInMinutes !== undefined ? info.delayInMinutes : period || 0) * 60000;
        var a = alarms[name] = { name: name, scheduledTime: when, periodInMinutes: period };
        (function arm() {
          a.timer = setTimer(function () {
            c.alarms.onAlarm._fire({ name: a.name, scheduledTime: a.scheduledTime, periodInMinutes: a.periodInMinutes });
            if (period) { a.scheduledTime = Date.now() + period * 60000; arm(); } else delete alarms[name];
          }, Math.max(0, a.scheduledTime - Date.now()));
        })();
        return Promise.resolve();
      },
      get: function (name, cb) {
        if (typeof name === 'function') { cb = name; name = ''; }
        var a = alarms[name || ''];
        return done(ext, a ? { name: a.name, scheduledTime: a.scheduledTime, periodInMinutes: a.periodInMinutes } : undefined, cb);
      },
      getAll: function (cb) {
        return done(ext, Object.keys(alarms).map(function (k) { var a = alarms[k]; return { name: a.name, scheduledTime: a.scheduledTime, periodInMinutes: a.periodInMinutes }; }), cb);
      },
      clear: function (name, cb) {
        if (typeof name === 'function') { cb = name; name = ''; }
        var a = alarms[name || ''];
        if (a) { clearTimer(a.timer); delete alarms[name || '']; }
        return done(ext, !!a, cb);
      },
      clearAll: function (cb) { Object.keys(alarms).forEach(function (k) { clearTimer(alarms[k].timer); delete alarms[k]; }); return done(ext, true, cb); },
      onAlarm: event()
    };
    var menus = { create: function (p, cb) { if (cb) setTimer(cb, 0); return (p && p.id) || ++n; }, update: stub(ext), remove: stub(ext), removeAll: stub(ext), onClicked: event(), onShown: event(), onHidden: event(), refresh: stub(ext), ContextType: {}, ItemType: {} };
    c.contextMenus = menus;
    c.menus = menus;
    c.notifications = {
      create: function (id, opts, cb) {
        if (typeof id === 'object') { cb = opts; opts = id; id = ''; }
        opts = opts || {};
        return call(ext, 'notify', { title: opts.title || '', text: opts.message || '', id: id || String(++n) }, cb);
      },
      clear: function (id, cb) { return done(ext, true, cb); },
      getAll: function (cb) { return done(ext, {}, cb); },
      update: function (id, o, cb) { return done(ext, true, cb); },
      getPermissionLevel: function (cb) { return done(ext, 'granted', cb); },
      onClicked: event(), onClosed: event(), onButtonClicked: event()
    };
    var m = x.manifest || {};
    c.permissions = {
      contains: function (p, cb) { return done(ext, true, cb); },
      getAll: function (cb) { return done(ext, { permissions: m.permissions || [], origins: m.host_permissions || [] }, cb); },
      request: function (p, cb) { return done(ext, true, cb); },
      remove: function (p, cb) { return done(ext, true, cb); },
      onAdded: event(), onRemoved: event()
    };
    c.declarativeNetRequest = {
      MAX_NUMBER_OF_DYNAMIC_RULES: 30000, MAX_NUMBER_OF_SESSION_RULES: 5000, MAX_NUMBER_OF_REGEX_RULES: 1000,
      GUARANTEED_MINIMUM_STATIC_RULES: 30000, MAX_NUMBER_OF_ENABLED_STATIC_RULESETS: 50,
      updateDynamicRules: stub(ext), updateSessionRules: stub(ext), updateEnabledRulesets: stub(ext), updateStaticRules: stub(ext),
      getDynamicRules: function (f, cb) { if (typeof f === 'function') cb = f; return done(ext, [], cb); },
      getSessionRules: function (f, cb) { if (typeof f === 'function') cb = f; return done(ext, [], cb); },
      getEnabledRulesets: function (cb) { return done(ext, ((m.declarative_net_request || {}).rule_resources || []).filter(function (r) { return r.enabled; }).map(function (r) { return r.id; }), cb); },
      getAvailableStaticRuleCount: function (cb) { return done(ext, 30000, cb); },
      isRegexSupported: function (r, cb) { return done(ext, { isSupported: true }, cb); },
      setExtensionActionOptions: stub(ext),
      onRuleMatchedDebug: event()
    };
    var request = { addListener: function () {}, removeListener: function () {}, hasListener: function () { return false; }, hasListeners: function () { return false; } };
    c.webRequest = { onBeforeRequest: request, onBeforeSendHeaders: request, onSendHeaders: request, onHeadersReceived: request, onAuthRequired: request, onResponseStarted: request, onBeforeRedirect: request, onCompleted: request, onErrorOccurred: request, handlerBehaviorChanged: stub(ext) };
    c.webNavigation = { onBeforeNavigate: event(), onCommitted: event(), onDOMContentLoaded: event(), onCompleted: event(), onHistoryStateUpdated: event(), onErrorOccurred: event(), onReferenceFragmentUpdated: event(), onCreatedNavigationTarget: event(), onTabReplaced: event(),
      getAllFrames: function (d, cb) { return done(ext, [{ frameId: 0, parentFrameId: -1, url: '' }], cb); }, getFrame: function (d, cb) { return done(ext, { frameId: 0, parentFrameId: -1, url: '' }, cb); } };
    c.commands = { getAll: function (cb) { return done(ext, [], cb); }, onCommand: event() };
    c.offscreen = { createDocument: stub(ext), closeDocument: stub(ext), hasDocument: function (cb) { return done(ext, false, cb); }, Reason: {} };
    c.sidePanel = { setOptions: stub(ext), setPanelBehavior: stub(ext), open: stub(ext), getOptions: function (o, cb) { return done(ext, {}, cb); } };
    c.identity = {
      getRedirectURL: function (p) { return 'https://' + ext + '.chromiumapp.org/' + (p || ''); },
      launchWebAuthFlow: function (d, cb) { return done(ext, undefined, cb, 'Signing in through an extension isn’t supported in this browser'); },
      getAuthToken: function (d, cb) { if (typeof d === 'function') cb = d; return done(ext, undefined, cb, 'Not supported in this browser'); }
    };
    c.management = { getSelf: function (cb) { return done(ext, { id: ext, name: m.name, version: m.version, enabled: true, installType: 'normal', type: 'extension' }, cb); } };
    c.tts = { speak: stub(ext), stop: stub(ext), getVoices: function (cb) { return done(ext, [], cb); } };
    return c;
  }

  function apiFor(ext) { return apis[ext] || (apis[ext] = makeChrome(ext)); }

  // A message for this context's extension: its onMessage listeners, and the answer back.
  function receive(api, pk) {
    var answered = false, keep = false;
    function respond(v, error) {
      if (answered) return;
      answered = true;
      post({ ext: api.runtime.id, op: 'reply', reply: pk.reply, value: v === undefined ? null : v, none: v === undefined, error: error });
    }
    if (!api.runtime.onMessage.hasListeners()) {
      respond(undefined, 'Could not establish connection. Receiving end does not exist.');
      return;
    }
    var out = api.runtime.onMessage._fire(pk.msg, pk.sender, function (v) { respond(v); });
    out.forEach(function (r) {
      if (r === true) keep = true;
      else if (r && typeof r.then === 'function') {
        keep = true;
        r.then(function (v) { respond(v); }, function (e) { respond(undefined, String(e && e.message || e)); });
      }
    });
    if (!keep) respond(undefined);
  }

  function deliver(pk) {
    if (!pk || pk.token !== setup.token) return;
    // In a page, only an extension whose content script ran here has a chrome to talk to.
    var api = !pk.ext ? null : kind === 'page' && !apis[pk.ext] ? null : apiFor(pk.ext);
    if (!api && pk.kind === 'message') {
      post({ ext: pk.ext, op: 'reply', reply: pk.reply, value: null, none: true, error: 'Could not establish connection. Receiving end does not exist.' });
      return;
    }
    switch (pk.kind) {
      case 'answer': answer(pk); break;
      case 'message': if (api) receive(api, pk); break;
      case 'changed':
        if (!api) break;
        var area = api.storage[pk.area];
        if (area) area.onChanged._fire(pk.changes);
        api.storage.onChanged._fire(pk.changes, pk.area);
        break;
      case 'connect':
        if (!api) break;
        api.runtime.onConnect._fire(makePort(pk.ext, pk.port, pk.name, pk.sender));
        break;
      case 'port':
        if (ports[pk.port]) ports[pk.port].port.onMessage._fire(pk.msg, ports[pk.port].port);
        break;
      case 'portClosed':
        if (ports[pk.port]) {
          var p = ports[pk.port].port, r = pk.error && api && api.runtime;
          delete ports[pk.port];
          if (r) r.lastError = { message: pk.error };
          try { p.onDisconnect._fire(p); } finally { if (r) r.lastError = undefined; }
        }
        break;
      case 'event':
        if (!api) break;
        var parts = String(pk.name).split('.'), target = api;
        for (var i = 0; i < parts.length && target; i++) target = target[parts[i]];
        if (target && target._fire) target._fire.apply(null, pk.args || []);
        break;
      case 'run':
        // chrome.scripting.executeScript: the browser hands the function in; this runs it with the extension's chrome.
        if (!api) break;
        // Chrome's answer: one entry per frame the script ran in; here, the top one.
        var reply = function (v, e) { post({ ext: pk.ext, op: 'reply', reply: pk.reply, value: e ? null : [{ frameId: 0, documentId: '', result: v === undefined ? null : v }], error: e }); };
        try {
          var r = pk.run(api, api);
          if (r && typeof r.then === 'function') r.then(function (v) { reply(v); }, function (e) { reply(undefined, String(e)); });
          else reply(r);
        } catch (e) { reply(undefined, String(e && e.message || e)); }
        break;
      case 'css':
        sheet('search-ext-run-' + (++n), pk.css || '');
        break;
    }
  }

  // A content script the engine injected itself, only where its patterns match (WebKitGTK's
  // user scripts with allow lists): no matching left to do here.
  function runScript(pk, fn) {
    if (!pk || pk.token !== setup.token || kind !== 'page') return;
    inject({ ext: pk.ext, css: pk.css, run_at: pk.run_at, run: fn });
  }

  function inject(s) {
    if (s.css) sheet('search-ext-' + (++n), s.css);
    if (!s.run) return;
    var go = function () {
      var api = apiFor(s.ext);
      // Some bundles look for chrome on the global object as they load (webextension-polyfill).
      // ponytail: one world for every extension, so the global is this one's only while it loads.
      var was = [window.chrome, window.browser];
      window.chrome = window.browser = api;
      try { s.run.call(window, api, api); } catch (e) { console.error('[extension ' + s.ext + ']', e); }
      finally { window.chrome = was[0]; window.browser = was[1]; }
    };
    var ready = function (f) { if (document.readyState !== 'loading') f(); else document.addEventListener('DOMContentLoaded', f, { once: true }); };
    if (s.run_at === 'document_start') go();
    else if (s.run_at === 'document_end') ready(go);
    else ready(function () { setTimer(go, 0); });
  }

  define(window, '__searchExt', { value: freeze({ deliver: deliver, runScript: runScript }), writable: false, configurable: false, enumerable: false });

  function sheet(id, css) {
    try {
      var s = new CSSStyleSheet();
      s.replaceSync(css);
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat([s]);
    } catch (e) {
      var el = document.createElement('style');
      el.id = id;
      el.textContent = css;
      (document.head || document.documentElement).appendChild(el);
    }
  }

  // ---- in a page: the content scripts whose patterns match it ----
  if (kind === 'page') {
    // Chrome's match patterns: <all_urls>, or scheme://host/path with * in each.
    var cache = {};
    var pattern = function (p) {
      if (cache[p]) return cache[p];
      var re;
      if (p === '<all_urls>') re = /^(https?|file|ftp|wss?):/;
      else {
        var m = /^(\*|https?|file|ftp|wss?|urn):\/\/([^/]*)(\/.*)?$/.exec(p);
        if (!m) re = /^$/;
        else {
          var scheme = m[1] === '*' ? 'https?' : m[1];
          var host = m[2] === '*' ? '[^/]*' : m[2].indexOf('*.') === 0 ? '([^/]*\\.)?' + esc(m[2].slice(2)) : esc(m[2]);
          var path = (m[3] || '/').split('*').map(esc).join('.*');
          re = new RegExp('^' + scheme + ':\\/\\/' + host + '(:\\d+)?' + path + '$');
        }
      }
      return (cache[p] = re);
    };
    var esc = function (s) { return s.replace(/[.+?^${}()|[\]\\/]/g, '\\$&'); };
    var any = function (list, url) { return (list || []).some(function (p) { return pattern(p).test(url); }); };
    var url = location.href.split('#')[0];
    var top = window === window.top;
    scripts.forEach(function (s) {
      if (!top && !s.all_frames) return;
      if (any(s.matches, url) && !any(s.exclude, url)) inject(s);
    });
    return;
  }

  // ---- in an extension's own page ----
  // Chrome has these; older WebKit does not, and compiled `using` blocks throw without them.
  ['dispose', 'asyncDispose'].forEach(function (k) {
    if (!Symbol[k]) Object.defineProperty(Symbol, k, { value: Symbol('Symbol.' + k) });
  });
  var api = apiFor(setup.id);
  var target = window.chrome || {};
  for (var k in api) target[k] = api[k];
  try { window.chrome = target; } catch (e) {}
  window.browser = target;
  if (kind === 'background') {
    // A service worker's own words, in a page.
    var sw = (((exts[setup.id] || {}).manifest || {}).background || {}).service_worker;
    var workerUrl = sw ? new URL(String(sw).replace(/^\//, ''), location.href).href : location.href;
    window.importScripts = function () {
      [].slice.call(arguments).forEach(function (u) {
        var req = new XMLHttpRequest();
        // As in a worker: relative to the worker's own script, not to this page.
        req.open('GET', new URL(u, workerUrl).href, false);
        req.send();
        if (req.status && req.status !== 200 || !req.responseText) throw new DOMException('Failed to load ' + u, 'NetworkError');
        // A classic script, as a worker runs it: its top-level declarations become globals even
        // under 'use strict' (an indirect eval would keep them to itself). Its error is rethrown.
        var el = document.createElement('script'), err;
        var caught = function (e) { err = e.error || new Error(e.message); };
        el.textContent = req.responseText + '\n//# sourceURL=' + new URL(u, workerUrl).href;
        window.addEventListener('error', caught);
        (document.head || document.documentElement).appendChild(el);
        window.removeEventListener('error', caught);
        el.remove();
        if (err) throw err;
      });
    };
    window.registration = { scope: location.origin + '/', unregister: function () { return Promise.resolve(true); }, showNotification: function (t, o) { return api.notifications.create({ title: t, message: (o || {}).body || '' }); } };
    window.clients = { matchAll: function () { return Promise.resolve([]); }, claim: function () { return Promise.resolve(); }, openWindow: function (u) { return api.tabs.create({ url: u }); } };
    window.skipWaiting = function () { return Promise.resolve(); };
  }
  if (kind === 'popup') {
    // The popup's size, for the card it sits in (Chrome's popups are at most 800 by 600).
    // The body's own size: the document's grows with the card and would never shrink back.
    var size = function () {
      var b = document.body;
      if (!b) return;
      var m = getComputedStyle(b);
      var h = b.scrollHeight + (parseFloat(m.marginTop) || 0) + (parseFloat(m.marginBottom) || 0);
      var w = b.scrollWidth + (parseFloat(m.marginLeft) || 0) + (parseFloat(m.marginRight) || 0);
      post({ ext: setup.id, op: 'popup.size', w: Math.ceil(w), h: Math.ceil(h) });
    };
    window.addEventListener('load', function () { size(); setTimer(size, 300); });
    if (window.ResizeObserver) ready2(function () { new ResizeObserver(size).observe(document.body); });
    window.close = function () { post({ ext: setup.id, op: 'popup.close' }); };
    // Esc puts the card away, as a click outside Chrome's popup does.
    window.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && !e.defaultPrevented) post({ ext: setup.id, op: 'popup.close' });
    });
  }
  function ready2(f) { if (document.readyState !== 'loading') f(); else document.addEventListener('DOMContentLoaded', f, { once: true }); }
})();
