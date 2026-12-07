/* Push subscription bridge, exposed as window.blindallPush so the WASM
 * frontend does not need web-sys Push API bindings. Everything degrades
 * silently on browsers without push (or before the SW is ready). */
(function () {
  'use strict';

  function supported() {
    return (
      'serviceWorker' in navigator &&
      'PushManager' in window &&
      'Notification' in window
    );
  }

  function b64ToUint8(base64url) {
    const padding = '='.repeat((4 - (base64url.length % 4)) % 4);
    const base64 = (base64url + padding).replace(/-/g, '+').replace(/_/g, '/');
    const raw = atob(base64);
    const out = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i += 1) out[i] = raw.charCodeAt(i);
    return out;
  }

  function subToJSON(sub) {
    return {
      endpoint: sub.endpoint,
      keys: {
        p256dh: btoa(String.fromCharCode.apply(null, new Uint8Array(sub.getKey('p256dh'))))
          .replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''),
        auth: btoa(String.fromCharCode.apply(null, new Uint8Array(sub.getKey('auth'))))
          .replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''),
      },
    };
  }

  async function registration() {
    const reg = await navigator.serviceWorker.getRegistration('/');
    return reg || null;
  }

  window.blindallPush = {
    supported,

    /* 'default' | 'granted' | 'denied' | 'unsupported' */
    permission() {
      if (!supported()) return 'unsupported';
      return Notification.permission;
    },

    async isSubscribed() {
      if (!supported()) return false;
      const reg = await registration();
      if (!reg) return false;
      const sub = await reg.pushManager.getSubscription();
      return !!sub;
    },

    /* Asks the permission, subscribes with the server public key and
     * registers the endpoint on the API. Returns true when the full chain
     * succeeded. */
    async subscribe() {
      if (!supported()) return false;
      const perm = await Notification.requestPermission();
      if (perm !== 'granted') return false;
      const keyResp = await fetch('/api/v1/push/vapid-key', { credentials: 'include' });
      if (!keyResp.ok) return false;
      const publicKey = (await keyResp.json()).public_key;
      if (!publicKey) return false;
      const reg = await registration();
      if (!reg) return false;
      const sub = await reg.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: b64ToUint8(publicKey),
      });
      const resp = await fetch('/api/v1/push/subscription', {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(subToJSON(sub)),
      });
      return resp.ok;
    },

    async unsubscribe() {
      if (!supported()) return false;
      const reg = await registration();
      if (!reg) return false;
      const sub = await reg.pushManager.getSubscription();
      if (!sub) return true;
      await fetch('/api/v1/push/subscription', {
        method: 'DELETE',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ endpoint: sub.endpoint }),
      });
      await sub.unsubscribe();
      return true;
    },
  };
})();
