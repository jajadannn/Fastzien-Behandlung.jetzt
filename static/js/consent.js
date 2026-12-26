// Google Ads conversion tag, loaded only after the visitor allows it (§ 25 TDDDG).
// The choice is kept in localStorage; "Cookie-Einstellungen" in the footer asks again.
(function () {
  var ID = 'AW-18507567266', KEY = 'faszien-consent';
  var loaded = false;

  function load() {
    if (loaded) return;
    loaded = true;
    window.dataLayer = window.dataLayer || [];
    window.gtag = function () { window.dataLayer.push(arguments); };
    // Consent Mode v2 (Google's EU user consent policy): denied until the visitor allows all.
    window.gtag('consent', 'default', { ad_storage: 'denied', ad_user_data: 'denied', ad_personalization: 'denied', analytics_storage: 'denied' });
    window.gtag('consent', 'update', { ad_storage: 'granted', ad_user_data: 'granted', ad_personalization: 'granted', analytics_storage: 'granted' });
    window.gtag('js', new Date());
    window.gtag('config', ID);
    var s = document.createElement('script');
    s.async = true;
    s.src = 'https://www.googletagmanager.com/gtag/js?id=' + ID;
    document.head.appendChild(s);
  }

  function choice() { try { return localStorage.getItem(KEY); } catch (e) { return null; } }
  function remember(v) { try { localStorage.setItem(KEY, v); } catch (e) { /* private mode: ask again next visit */ } }

  function banner(opener) {
    var existing = document.getElementById('consent-banner');
    if (existing) { existing.querySelector('button').focus(); return; }
    var box = document.createElement('div');
    box.id = 'consent-banner';
    box.className = 'consent-banner';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', 'Einwilligung zu Google Ads');
    box.innerHTML = '<p>Darf Google Ads Cookies setzen? So sehe ich, ob eine Anzeige zu Buchungen führt. Google erhält Daten über deinen Besuch und kann dir passende Werbung zeigen. '
      + '<a href="/datenschutz#dp-4">Mehr dazu</a></p>'
      + '<div class="consent-actions"><button type="button" data-consent="denied">Ablehnen</button>'
      + '<button type="button" data-consent="granted">Erlauben</button></div>';
    function choose(v) {
      remember(v);
      var hadFocus = box.contains(document.activeElement);
      box.remove();
      document.body.style.paddingBottom = '';
      if (hadFocus) {
        var target = opener || document.getElementById('main-content');
        if (target) target.focus({ preventScroll: true });
      }
      if (v === 'granted') load();
      else if (loaded) window.gtag('consent', 'update', { ad_storage: 'denied', ad_user_data: 'denied', ad_personalization: 'denied', analytics_storage: 'denied' });
    }
    box.addEventListener('click', function (e) {
      var v = e.target.getAttribute && e.target.getAttribute('data-consent');
      if (v) choose(v);
    });
    box.addEventListener('keydown', function (e) { if (e.key === 'Escape') choose('denied'); });
    document.body.appendChild(box);
    // Everything behind the banner can still be scrolled into view.
    document.body.style.paddingBottom = box.offsetHeight + 24 + 'px';
    if (opener) box.querySelector('button').focus();
  }

  // Called by booking.js after a confirmed booking; does nothing without consent.
  window.faszienConversion = function () {
    if (loaded) window.gtag('event', 'conversion', { send_to: ID + '/Zje9CKytxL8dEKKhjPlE' });
  };

  // Click-to-call conversion: report the tap, then open the dialler. The timeout keeps the call
  // working if Google never answers (blocked, offline).
  document.addEventListener('click', function (e) {
    var a = loaded && e.target.closest && e.target.closest('a[href^="tel:"]');
    if (!a) return;
    e.preventDefault();
    var done = false, go = function () { if (!done) { done = true; window.location = a.href; } };
    window.gtag('event', 'conversion', { send_to: ID + '/H5PICJi6xb8dEKKhjPlE', value: 1.0, currency: 'EUR', event_callback: go });
    setTimeout(go, 800);
  });

  function start() {
    var c = choice();
    if (c === 'granted') load();
    else if (c !== 'denied') banner();
    document.addEventListener('click', function (e) {
      var opener = e.target.closest && e.target.closest('[data-consent-settings]');
      if (!opener) return;
      e.preventDefault();
      banner(opener);
    });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
})();
