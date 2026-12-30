// Passkeys, for a web view that has none of its own: navigator.credentials and PublicKeyCredential as
// the standard has them, answered by the browser from the Bitwarden vault. In the page's own world,
// before its scripts, in the top frame only. Nothing here is trusted: the browser reads the page's
// address itself, asks the person each time, and does all the signing.
(function () {
  // Whether the browser can hold a page's request until the person picks a passkey in the list under the field.
  var underField = false;
  if (window.__searchPasskey || !window.isSecureContext || !/^https?:$/.test(location.protocol)) return;
  function tell(m) {
    m = JSON.stringify(m);
    if (window.__searchPost) window.__searchPost('searchPasskey', m);
    else window.webkit.messageHandlers.searchPasskey.postMessage(m);
  }
  function b64(v) {
    var a = v instanceof ArrayBuffer ? new Uint8Array(v) : ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : null;
    if (!a) throw new TypeError('Not a BufferSource');
    var s = '';
    for (var i = 0; i < a.length; i++) s += String.fromCharCode(a[i]);
    return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function bytes(s) {
    var b = atob(String(s).replace(/-/g, '+').replace(/_/g, '/')), a = new Uint8Array(b.length);
    for (var i = 0; i < b.length; i++) a[i] = b.charCodeAt(i);
    return a.buffer;
  }

  // The interfaces. Sites test for them, for their static methods, and with instanceof.
  function kind(name, parent, getters) {
    var C = { [name]: function () { throw new TypeError('Illegal constructor'); } }[name];
    if (parent) { C.prototype = Object.create(parent.prototype, { constructor: { value: C, writable: true, configurable: true } }); Object.setPrototypeOf(C, parent); }
    Object.defineProperty(C.prototype, Symbol.toStringTag, { value: name, configurable: true });
    getters.forEach(function (g) {
      Object.defineProperty(C.prototype, g, { get: function () { return held.get(this)[g]; }, enumerable: true, configurable: true });
    });
    Object.defineProperty(window, name, { value: C, writable: true, configurable: true });
    return C;
  }
  var held = new WeakMap();
  function make(C, values) { var o = Object.create(C.prototype); held.set(o, values); return o; }
  var Base = window.Credential || kind('Credential', null, ['id', 'type']);
  var Key = kind('PublicKeyCredential', Base, ['id', 'type', 'rawId', 'response', 'authenticatorAttachment']);
  var Response = kind('AuthenticatorResponse', null, ['clientDataJSON']);
  var Made = kind('AuthenticatorAttestationResponse', Response, ['attestationObject']);
  var Signed = kind('AuthenticatorAssertionResponse', Response, ['authenticatorData', 'signature', 'userHandle']);
  Made.prototype.getAuthenticatorData = function () { return held.get(this).authenticatorData; };
  Made.prototype.getPublicKey = function () { return held.get(this).publicKey; };
  Made.prototype.getPublicKeyAlgorithm = function () { return held.get(this).publicKeyAlgorithm; };
  Made.prototype.getTransports = function () { return held.get(this).transports.slice(); };
  Key.prototype.getClientExtensionResults = function () { return JSON.parse(JSON.stringify(held.get(this).json.clientExtensionResults)); };
  Key.prototype.toJSON = function () { return JSON.parse(JSON.stringify(held.get(this).json)); };
  var yes = function (v) { return function () { return Promise.resolve(v); }; };
  Key.isUserVerifyingPlatformAuthenticatorAvailable = yes(true);
  Key.isConditionalMediationAvailable = yes(underField);
  Key.getClientCapabilities = yes({
    conditionalCreate: false, conditionalGet: underField, hybridTransport: false, passkeyPlatformAuthenticator: true,
    userVerifyingPlatformAuthenticator: true, relatedOrigins: false,
  });
  function opened(list) { return (list || []).map(function (c) { return Object.assign({}, c, { id: bytes(c.id) }); }); }
  Key.parseCreationOptionsFromJSON = function (o) {
    return Object.assign({}, o, { challenge: bytes(o.challenge), user: Object.assign({}, o.user, { id: bytes(o.user.id) }), excludeCredentials: opened(o.excludeCredentials) });
  };
  Key.parseRequestOptionsFromJSON = function (o) {
    return Object.assign({}, o, { challenge: bytes(o.challenge), allowCredentials: opened(o.allowCredentials) });
  };

  function credential(j) {
    var r = {}, from = j.response;
    ['clientDataJSON', 'attestationObject', 'authenticatorData', 'publicKey', 'signature', 'userHandle'].forEach(function (k) {
      if (k in from) r[k] = from[k] === null ? null : bytes(from[k]);
    });
    r.publicKeyAlgorithm = from.publicKeyAlgorithm;
    r.transports = from.transports;
    if (from.userHandle === null) delete from.userHandle;
    return make(Key, { id: j.id, type: j.type, rawId: bytes(j.rawId), authenticatorAttachment: j.authenticatorAttachment,
      response: make('attestationObject' in r ? Made : Signed, r), json: j });
  }

  var waiting = {}, n = 0;
  function settle(id) { var w = waiting[id]; delete waiting[id]; if (w) { clearTimeout(w.timer); if (w.signal) w.signal.removeEventListener('abort', w.stop); } return w; }
  function fault(e) { return e.name === 'TypeError' ? new TypeError(e.message) : new DOMException(e.message, e.name); }
  // The browser's answer: {ok: the credential} or {error: {name, message}}. First {send: a code}: a frame in
  // the page can post as this script does, and only the top page hears the code that lets a request through.
  Object.defineProperty(window, '__searchPasskey', { value: function (id, said) {
    if (said.send) { if (waiting[id]) tell(Object.assign({ code: said.send }, waiting[id].ask)); return; }
    var w = settle(id);
    if (!w) return;
    if (said.fallback) { was[w.what](w.rawOptions).then(w.yes, w.no); return; }
    if (said.ok) w.yes(credential(said.ok)); else w.no(fault(said.error));
  } });

  function names(list) { return (list || []).map(function (c) { return { type: String(c.type), id: b64(c.id) }; }); }
  function str(v) { return v === undefined || v === null ? undefined : String(v); }
  function asked(what, o) {
    var ext = { credProps: !!(o.extensions && o.extensions.credProps) };
    if (what === 'get') return { challenge: b64(o.challenge), rpId: str(o.rpId), allowCredentials: names(o.allowCredentials), userVerification: str(o.userVerification), extensions: ext };
    var s = o.authenticatorSelection || {};
    return {
      challenge: b64(o.challenge), rp: { id: str(o.rp.id), name: str(o.rp.name) },
      user: { id: b64(o.user.id), name: str(o.user.name), displayName: str(o.user.displayName) },
      pubKeyCredParams: Array.from(o.pubKeyCredParams, function (p) { return { type: String(p.type), alg: Number(p.alg) }; }),
      excludeCredentials: names(o.excludeCredentials), extensions: ext,
      authenticatorSelection: { residentKey: str(s.residentKey), requireResidentKey: !!s.requireResidentKey, userVerification: str(s.userVerification) },
    };
  }
  function ask(what, options) {
    return new Promise(function (yes, no) {
      var o = options.publicKey, signal = options.signal, id = ++n;
      if (signal && signal.aborted) throw signal.reason;
      // Asked on load by many sign-in pages, for the list under the field: never a card of its own.
      var list = what === 'get' && options.mediation === 'conditional';
      if (options.mediation === 'conditional' && !(list && underField)) throw new DOMException('Not available here.', 'NotSupportedError');
      if (options.mediation === 'silent') return yes(null);
      var m = { kind: what, id: id, options: asked(what, o), list: list };
      function give(why) { if (settle(id)) { tell({ kind: 'cancel', id: id }); no(why); } }
      var stop = function () { give(signal.reason); };
      waiting[id] = { ask: m, what: what, rawOptions: options, yes: yes, no: no, signal: signal, stop: stop, timer: list ? 0 : setTimeout(function () {
        give(new DOMException('The request timed out.', 'NotAllowedError'));
      }, Math.min(600000, Math.max(60000, Number(o.timeout) || 300000))) };
      if (signal) signal.addEventListener('abort', stop);
      tell({ kind: 'hello', id: id });
    });
  }

  var had = navigator.credentials;
  function other(name) {
    return had && had[name] ? had[name].bind(had) : function () { return name === 'create' ? Promise.reject(new DOMException('Not supported.', 'NotSupportedError')) : Promise.resolve(null); };
  }
  var was = { get: other('get'), create: other('create') };
  var on = had || {};
  ['get', 'create'].forEach(function (name) {
    Object.defineProperty(on, name, { configurable: true, writable: true, enumerable: true, value: function (options) {
      return options && options.publicKey ? ask(name, options) : was[name](options);
    } });
  });
  if (!had) {
    on.store = function () { return Promise.reject(new DOMException('Not supported.', 'NotSupportedError')); };
    on.preventSilentAccess = function () { return Promise.resolve(); };
    Object.defineProperty(on, Symbol.toStringTag, { value: 'CredentialsContainer' });
    Object.defineProperty(Navigator.prototype, 'credentials', { configurable: true, enumerable: true, get: function () { return on; } });
  }
})();
