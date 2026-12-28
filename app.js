(function () {
  'use strict';

  var REPO = 'kldhsh123/FluxScale';
  var FALLBACK_TAG = 'v0.2.10';
  var RELEASES_URL = 'https://github.com/' + REPO + '/releases';
  var LATEST_URL = RELEASES_URL + '/latest';

  var state = {
    lang: document.documentElement.getAttribute('data-lang') === 'zh' ? 'zh' : 'en',
    theme: document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light',
    arch: 'x64',
    release: null
  };

  function t(key) {
    return window.FluxI18n.get(state.lang, key);
  }

  function formatBytes(bytes) {
    if (!bytes || typeof bytes !== 'number') return '—';
    var units = ['B', 'KB', 'MB', 'GB'];
    var i = 0;
    var val = bytes;
    while (val >= 1024 && i < units.length - 1) {
      val /= 1024;
      i += 1;
    }
    return val.toFixed(val >= 100 ? 0 : 1) + ' ' + units[i];
  }

  function formatDate(iso) {
    if (!iso) return t('download.fallbackDate');
    try {
      var d = new Date(iso);
      return new Intl.DateTimeFormat(state.lang === 'zh' ? 'zh-CN' : 'en-US', {
        year: 'numeric',
        month: 'short',
        day: 'numeric'
      }).format(d);
    } catch (e) {
      return iso.slice(0, 10);
    }
  }

  function applyLanguage(lang, persist) {
    state.lang = lang === 'zh' ? 'zh' : 'en';
    document.documentElement.lang = state.lang === 'zh' ? 'zh-CN' : 'en';
    document.documentElement.setAttribute('data-lang', state.lang);

    if (persist) {
      try {
        localStorage.setItem('fluxscale-lang', state.lang);
      } catch (e) {}
    }

    document.title = t('meta.title');
    var metaDesc = document.querySelector('meta[name="description"]');
    if (metaDesc) metaDesc.setAttribute('content', t('meta.description'));

    var nodes = document.querySelectorAll('[data-i18n]');
    for (var i = 0; i < nodes.length; i += 1) {
      var key = nodes[i].getAttribute('data-i18n');
      var text = t(key);
      if (text) nodes[i].textContent = text;
    }

    var shot = document.getElementById('appScreenshot');
    if (shot) {
      shot.src = t('meta.screenshot');
      shot.alt = t('meta.screenshotAlt');
    }

    updateThemeToggleLabel();
    renderReleaseDownloads();
  }

  function updateThemeToggleLabel() {
    var btn = document.getElementById('themeToggle');
    if (!btn) return;
    var label = state.theme === 'dark' ? t('nav.themeToLight') : t('nav.themeToDark');
    btn.setAttribute('aria-label', label);
    btn.setAttribute('title', label);
  }

  function applyTheme(theme, persist) {
    state.theme = theme === 'dark' ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', state.theme);
    var metaTheme = document.getElementById('themeColorMeta');
    if (metaTheme) metaTheme.setAttribute('content', state.theme === 'dark' ? '#121211' : '#FBFBFA');
    if (persist) {
      try {
        localStorage.setItem('fluxscale-theme', state.theme);
      } catch (e) {}
    }
    updateThemeToggleLabel();
  }

  function pickAssets(release, arch) {
    var assets = (release && Array.isArray(release.assets)) ? release.assets : [];
    var isArm = arch === 'arm64';
    function matchArch(name) {
      var lower = name.toLowerCase();
      return isArm ? lower.indexOf('arm64') !== -1 : lower.indexOf('arm64') === -1;
    }
    var setup = null;
    var portable = null;
    var sha = null;
    for (var i = 0; i < assets.length; i += 1) {
      var a = assets[i];
      var name = a.name || '';
      if (!matchArch(name)) continue;
      if (/-Setup\.exe$/i.test(name)) setup = a;
      else if (/-Portable\.zip$/i.test(name)) portable = a;
      else if (/SHA256SUMS\.txt$/i.test(name)) sha = a;
    }
    return { setup: setup, portable: portable, sha: sha };
  }

  function renderReleaseDownloads() {
    var tag = (state.release && state.release.tag_name) ? state.release.tag_name : FALLBACK_TAG;
    var releaseUrl = (state.release && state.release.html_url) ? state.release.html_url : LATEST_URL;

    var heroVer = document.getElementById('heroVersionText');
    var heroPill = document.getElementById('heroVersionPill');
    var relTag = document.getElementById('releaseTag');
    var relDate = document.getElementById('releaseDate');

    if (heroVer) heroVer.textContent = tag;
    if (heroPill) heroPill.href = releaseUrl;
    if (relTag) relTag.textContent = tag;
    if (relDate) {
      relDate.textContent = state.release && state.release.published_at
        ? formatDate(state.release.published_at)
        : t('download.fallbackDate');
    }

    var picked = pickAssets(state.release, state.arch);
    var verNum = tag.replace(/^v/i, '');
    var archSuffix = state.arch === 'arm64' ? '-arm64' : '';

    var setupBtn = document.getElementById('setupDownloadBtn');
    var setupLabel = document.getElementById('setupBtnLabel');
    var setupFile = document.getElementById('setupFilename');
    var setupSize = document.getElementById('setupSize');

    var portableBtn = document.getElementById('portableDownloadBtn');
    var portableLabel = document.getElementById('portableBtnLabel');
    var portableFile = document.getElementById('portableFilename');
    var portableSize = document.getElementById('portableSize');

    var shaLink = document.getElementById('shaLink');
    var arm64Notice = document.getElementById('arm64Notice');

    if (picked.setup) {
      setupBtn.href = picked.setup.browser_download_url;
      setupLabel.textContent = t('download.downloadSetup');
      setupFile.textContent = picked.setup.name;
      setupSize.textContent = formatBytes(picked.setup.size);
    } else {
      setupBtn.href = releaseUrl;
      setupLabel.textContent = state.arch === 'arm64' && state.release ? t('download.openReleases') : t('download.downloadSetup');
      setupFile.textContent = 'FluxScale-' + verNum + archSuffix + '-Setup.exe';
      setupSize.textContent = '—';
    }

    if (picked.portable) {
      portableBtn.href = picked.portable.browser_download_url;
      portableLabel.textContent = t('download.downloadPortable');
      portableFile.textContent = picked.portable.name;
      portableSize.textContent = formatBytes(picked.portable.size);
    } else {
      portableBtn.href = releaseUrl;
      portableLabel.textContent = state.arch === 'arm64' && state.release ? t('download.openReleases') : t('download.downloadPortable');
      portableFile.textContent = 'FluxScale-' + verNum + archSuffix + '-Portable.zip';
      portableSize.textContent = '—';
    }

    if (shaLink) {
      shaLink.href = picked.sha ? picked.sha.browser_download_url : releaseUrl;
    }

    if (arm64Notice) {
      var showArmNotice = state.arch === 'arm64' && !picked.setup && !picked.portable;
      arm64Notice.hidden = !showArmNotice;
    }
  }

  function fetchLatestRelease() {
    if (typeof window.fetch !== 'function') return;
    fetch('https://api.github.com/repos/' + REPO + '/releases/latest', {
      headers: { Accept: 'application/vnd.github+json' }
    })
      .then(function (res) {
        if (!res.ok) throw new Error('HTTP ' + res.status);
        return res.json();
      })
      .then(function (data) {
        if (data && data.tag_name) {
          state.release = data;
          renderReleaseDownloads();
        }
      })
      .catch(function () {
        renderReleaseDownloads();
      });
  }

  function initArchTabs() {
    var tabs = document.querySelectorAll('.arch-tab');
    for (var i = 0; i < tabs.length; i += 1) {
      tabs[i].addEventListener('click', function () {
        var nextArch = this.getAttribute('data-arch') === 'arm64' ? 'arm64' : 'x64';
        state.arch = nextArch;
        for (var j = 0; j < tabs.length; j += 1) {
          var active = tabs[j].getAttribute('data-arch') === nextArch;
          tabs[j].classList.toggle('is-active', active);
          tabs[j].setAttribute('aria-selected', active ? 'true' : 'false');
        }
        renderReleaseDownloads();
      });
    }
  }

  function initAccordion() {
    var triggers = document.querySelectorAll('.accordion-trigger');
    for (var i = 0; i < triggers.length; i += 1) {
      triggers[i].addEventListener('click', function () {
        var expanded = this.getAttribute('aria-expanded') === 'true';
        this.setAttribute('aria-expanded', expanded ? 'false' : 'true');
        var panel = this.nextElementSibling;
        if (panel) panel.hidden = expanded;
      });
    }
  }

  function initReveal() {
    var targets = document.querySelectorAll('.reveal');
    if (!('IntersectionObserver' in window)) {
      for (var i = 0; i < targets.length; i += 1) targets[i].classList.add('is-visible');
      return;
    }
    var observer = new IntersectionObserver(function (entries) {
      for (var i = 0; i < entries.length; i += 1) {
        if (entries[i].isIntersecting) {
          entries[i].target.classList.add('is-visible');
          observer.unobserve(entries[i].target);
        }
      }
    }, { threshold: 0.08, rootMargin: '0px 0px -32px 0px' });

    for (var j = 0; j < targets.length; j += 1) {
      observer.observe(targets[j]);
    }
  }

  function init() {
    var themeBtn = document.getElementById('themeToggle');
    if (themeBtn) {
      themeBtn.addEventListener('click', function () {
        applyTheme(state.theme === 'dark' ? 'light' : 'dark', true);
      });
    }

    if (window.matchMedia) {
      var mq = window.matchMedia('(prefers-color-scheme: dark)');
      var onSysTheme = function (ev) {
        try {
          if (localStorage.getItem('fluxscale-theme')) return;
        } catch (e) {}
        applyTheme(ev.matches ? 'dark' : 'light', false);
      };
      if (typeof mq.addEventListener === 'function') mq.addEventListener('change', onSysTheme);
      else if (typeof mq.addListener === 'function') mq.addListener(onSysTheme);
    }

    var langBtn = document.getElementById('langToggle');
    if (langBtn) {
      langBtn.addEventListener('click', function () {
        applyLanguage(state.lang === 'zh' ? 'en' : 'zh', true);
      });
    }

    initArchTabs();
    initAccordion();
    initReveal();
    applyTheme(state.theme, false);
    applyLanguage(state.lang, false);
    fetchLatestRelease();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
