/* Tauri 2 <-> OpenConverter window.api bridge.
 * No-op when running inside Electron (window.api already provided by preload).
 * Exposes the exact same { invoke(method, data), on(channel, fn) } contract
 * with zero visual or behavioral changes to the existing renderer UI.
 */
(function () {
  if (window.api || !window.__TAURI__ || !window.__TAURI__.core) return;
  const { invoke: tauriInvoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const getCurrentWindow = window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow;

  window.api = {
    invoke(method, data) {
      return Promise.resolve()
        .then(() => tauriInvoke('oc_invoke', { method, data: data === undefined ? null : data }))
        .catch((err) => {
          throw err instanceof Error ? err : new Error(String(err));
        });
    },
    on(channel, handler) {
      if (typeof handler !== 'function') return () => {};
      let unlistenFn = null;
      let disposed = false;
      listen(channel, (evt) => handler(evt.payload)).then((fn) => {
        if (disposed) fn();
        else unlistenFn = fn;
      }).catch(() => {});
      return () => {
        disposed = true;
        if (unlistenFn) unlistenFn();
      };
    },
  };

  window.addEventListener('DOMContentLoaded', () => {
    const dragBar = document.querySelector('.window-bar-drag');
    if (dragBar && getCurrentWindow) {
      dragBar.addEventListener('mousedown', (e) => {
        if (e.button === 0 && e.detail === 1) {
          getCurrentWindow().startDragging().catch(() => {});
        }
      });
    }

    const overlay = document.getElementById('drop-overlay');
    const dropzone = document.getElementById('dropzone');
    const hideOverlay = () => {
      if (overlay) {
        overlay.classList.remove('show');
        setTimeout(() => { if (!overlay.classList.contains('show')) overlay.hidden = true; }, 200);
      }
      if (dropzone) dropzone.classList.remove('dragging');
    };

    listen('oc:drag-enter', () => {
      if (overlay) {
        overlay.hidden = false;
        requestAnimationFrame(() => overlay.classList.add('show'));
      }
      if (dropzone) dropzone.classList.add('dragging');
    }).catch(() => {});
    listen('oc:drag-leave', hideOverlay).catch(() => {});
    listen('oc:file-drop', (evt) => {
      hideOverlay();
      const paths = (evt.payload && Array.isArray(evt.payload.paths)) ? evt.payload.paths : [];
      if (paths.length > 0) {
        window.dispatchEvent(new CustomEvent('oc:drop-files', { detail: { paths } }));
      }
    }).catch(() => {});
  });
})();
