//! YouTube Shorts / media autoplay for WebKitGTK.
//!
//! Brave pattern (2026-12-02): Shorts stall after the first clip because
//! cross-origin iframe autoplay is gated by **website policies** on the
//! navigation (WebKitGTK ≥ 2.30), not only by
//! `media-playback-requires-user-gesture`. This module:
//!
//! 1. Calls `use_with_policies(AutoplayPolicy::Allow)` for YouTube /
//!    googlevideo navigations (AllowWithoutSound elsewhere).
//! 2. Injects a Shorts force-play / stuck-play safety net when the runtime
//!    WebKitGTK is older than 2.54 (IntersectionObserver video-layer bug
//!    #320588). This machine ships 2.52.x.
//!
//! Respects Accessibility → "Block autoplay" (`asx_a11y::autoplay_off`).
//!
//! Strip media controls (Brave): Back 5s / Skip to end / Next Short — operate
//! on the active page `<video>` via `page.eval` (works on watch + Shorts).

use crate::actions::register_action;
use crate::features::asx_a11y;
use crate::shell::Shell;
use copper_engine::{Frames, InjectionTime, PageView, UserScript, World};
use copper_engine_webkitgtk::WebKitPage;
use gtk4 as gtk;
use gtk4::prelude::*;
use std::sync::Once;
use webkit6::prelude::*;
use webkit6::{
    AutoplayPolicy, NavigationPolicyDecision, PolicyDecisionType, WebsitePolicies,
};

static LOGGED: Once = Once::new();

fn webkit_version() -> (u32, u32, u32) {
    (
        webkit6::functions::major_version(),
        webkit6::functions::minor_version(),
        webkit6::functions::micro_version(),
    )
}

fn needs_shorts_js_workaround() -> bool {
    let (maj, min, _) = webkit_version();
    maj < 2 || (maj == 2 && min < 54)
}

fn autoplay_for_uri(uri: &str) -> AutoplayPolicy {
    if asx_a11y::autoplay_blocked() {
        return AutoplayPolicy::Deny;
    }
    let u = uri.to_ascii_lowercase();
    if u.contains("youtube.com")
        || u.contains("youtu.be")
        || u.contains("youtube-nocookie.com")
        || u.contains("googlevideo.com")
        || u.contains("ytimg.com")
    {
        AutoplayPolicy::Allow
    } else {
        AutoplayPolicy::AllowWithoutSound
    }
}

pub fn register(shell: &Shell) {
    LOGGED.call_once(|| {
        let (maj, min, mic) = webkit_version();
        let js = if needs_shorts_js_workaround() {
            "shorts-js=on"
        } else {
            "shorts-js=off"
        };
        eprintln!(
            "Media: WebKitGTK={maj}.{min}.{mic}, autoplay=website-policies, inline=allowed, {js}"
        );
        if needs_shorts_js_workaround() {
            eprintln!(
                "WARNING: WebKitGTK < 2.54 — Shorts IntersectionObserver workaround enabled (bug 320588)."
            );
        }
    });
    register_action(shell, "media-seek-back", &[], |s| seek_relative(s, -5));
    register_action(shell, "media-skip-end", &[], skip_to_end);
    register_action(shell, "media-next-short", &[], next_short);
}

fn run_on_active(shell: &Shell, js: &str) {
    let Some(page) = shell.active_page() else {
        shell.toast("No active tab");
        return;
    };
    let weak = shell.downgrade();
    let script = js.to_string();
    glib::spawn_future_local(async move {
        let _ = page.eval(&script, &World::Page).await;
        let _ = weak; // keep shell alive for the eval
    });
}

pub fn skip_end(shell: &Shell) {
    skip_to_end(shell);
}

pub fn seek_back_5(shell: &Shell) {
    seek_relative(shell, -5);
}

pub fn go_next_short(shell: &Shell) {
    next_short(shell);
}

fn skip_to_end(shell: &Shell) {
    run_on_active(
        shell,
        r#"(function(){
  const v = document.querySelector('video');
  if (!v || !v.duration || v.duration === 0) return;
  v.currentTime = Math.max(0, v.duration - 0.5);
  v.play().catch(() => {});
})()"#,
    );
}

fn seek_relative(shell: &Shell, seconds: i32) {
    run_on_active(
        shell,
        &format!(
            r#"(function(){{
  const v = document.querySelector('video');
  if (!v) return;
  const d = (v.duration && isFinite(v.duration)) ? v.duration : 999999;
  v.currentTime = Math.max(0, Math.min(d, v.currentTime + ({seconds})));
}})()"#
        ),
    );
}

fn next_short(shell: &Shell) {
    let old_id = shell.active_id();
    let old_url = shell
        .active_page()
        .and_then(|p| p.url())
        .unwrap_or_default();
    let old_title = old_id
        .as_ref()
        .and_then(|id| shell.browser().tab(id).map(|t| t.title.clone()))
        .unwrap_or_default();

    // Prefer injected asxSkipShort (wheel fallback); else inline scroll.
    run_on_active(
        shell,
        r#"(function(){
  if (typeof window.asxSkipShort === 'function') {
    window.asxSkipShort();
    return;
  }
  const feed = document.querySelector(
    '#shorts-container, [class*="shorts-feed"], [role="feed"], ytd-reel-video-renderer, #contents'
  );
  const before = document.querySelector('video');
  if (feed) {
    feed.scrollBy({ top: window.innerHeight, behavior: 'instant' });
  }
  setTimeout(() => {
    const after = document.querySelector('video');
    if (!before || !after || before === after) {
      (after || before || document.body).dispatchEvent(
        new WheelEvent('wheel', { deltaY: 800, bubbles: true, cancelable: true })
      );
    }
  }, 350);
})()"#,
    );

    // After navigation, if memory spikes, hibernate the *old* tab — never kill the active one.
    let weak = shell.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_secs(5), move || {
        let Some(s) = weak.upgrade() else { return };
        let Some(active) = s.active_id() else { return };
        let Some(page) = s.active_page() else { return };
        let new_url = page.url().unwrap_or_default();
        let rss = crate::features::asx_session_stats::active_tab_rss_mib(&s).unwrap_or(0);
        if rss > 676 {
            let title = s
                .browser()
                .tab(&active)
                .map(|t| t.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| old_title.clone());
            s.toast(&format!("High memory: {title}"));
            if let Some(old) = old_id {
                if old != active || new_url != old_url {
                    crate::window::tabs::hibernate_background(&s, &old);
                }
            }
        }
    });
}

/// Check if a URL is YouTube-related (autoplay policies).
pub fn is_youtube_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("youtube.com")
        || u.contains("youtu.be")
        || u.contains("youtube-nocookie.com")
}

/// Watch / Shorts only — memory-monitor exemption (not the YouTube homepage).
pub fn is_youtube_watch_or_shorts(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("youtube.com/watch")
        || u.contains("youtube.com/shorts")
        || u.contains("youtu.be/")
}

fn media_btn(icon: &str, tip: &str, action: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("foot-button");
    b.add_css_class("flat");
    b.set_valign(gtk::Align::Center);
    b.set_tooltip_text(Some(tip));
    b.update_property(&[gtk::accessible::Property::Label(tip)]);
    b.set_action_name(Some(action));
    b
}

/// Topbar strip: Back 5s · Skip to end · Next Short.
/// Hidden entirely when the active page is not YouTube.
pub fn media_strip(shell: &Shell) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    row.add_css_class("asx-media-strip");
    row.set_valign(gtk::Align::Center);
    row.set_visible(false);

    let back_btn = media_btn(
        "media-seek-backward-symbolic",
        "Back 5s",
        "win.media-seek-back",
    );
    let skip_btn = media_btn(
        "media-skip-forward-symbolic",
        "Skip to end",
        "win.media-skip-end",
    );
    let next_btn = media_btn(
        "go-down-symbolic",
        "Next Short / next video",
        "win.media-next-short",
    );

    let shell_weak = shell.downgrade();
    let row_weak = row.downgrade();
    let back_weak = back_btn.downgrade();
    let skip_weak = skip_btn.downgrade();
    let next_weak = next_btn.downgrade();

    glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
        if let Some(shell) = shell_weak.upgrade() {
            let is_yt = shell
                .active_page()
                .and_then(|p| p.url())
                .as_deref()
                .map(is_youtube_url)
                .unwrap_or(false);
            if let Some(r) = row_weak.upgrade() {
                r.set_visible(is_yt);
            }
            if let Some(btn) = back_weak.upgrade() {
                btn.set_sensitive(is_yt);
            }
            if let Some(btn) = skip_weak.upgrade() {
                btn.set_sensitive(is_yt);
            }
            if let Some(btn) = next_weak.upgrade() {
                btn.set_sensitive(is_yt);
            }
        }
        glib::ControlFlow::Continue
    });

    row.append(&back_btn);
    row.append(&skip_btn);
    row.append(&next_btn);
    row
}

/// Wire per-navigation autoplay + optional Shorts JS. Call after ClearURLs
/// so dirty-URL rewrites win first.
pub fn dress(_shell: &Shell, page: &WebKitPage) {
    let widget = page.widget();
    let Some(view) = widget.downcast_ref::<webkit6::WebView>() else {
        return;
    };

    // Cross-origin Shorts iframes need gesture=false in settings AND
    // WebsitePolicies::Allow on the navigation (Brave FIX 1).
    if let Some(settings) = webkit6::prelude::WebViewExt::settings(view) {
        if !asx_a11y::autoplay_blocked() {
            settings.set_media_playback_requires_user_gesture(false);
        }
        settings.set_media_playback_allows_inline(true);
    }

    view.connect_decide_policy(move |_view, decision, kind| {
        if kind != PolicyDecisionType::NavigationAction {
            return false;
        }
        let Some(nav) = decision.downcast_ref::<NavigationPolicyDecision>() else {
            return false;
        };
        let Some(action) = nav.navigation_action() else {
            return false;
        };
        // Leave middle-click / ctrl-click new-tab handling to the engine.
        let mods = gdk4::ModifierType::from_bits_truncate(action.modifiers());
        let new_tab = action.navigation_type() == webkit6::NavigationType::LinkClicked
            && (action.mouse_button() == 2
                || mods.intersects(
                    gdk4::ModifierType::CONTROL_MASK | gdk4::ModifierType::META_MASK,
                ));
        if new_tab {
            return false;
        }
        let uri = action
            .request()
            .and_then(|r| r.uri())
            .unwrap_or_default();
        let policies = WebsitePolicies::builder()
            .autoplay(autoplay_for_uri(&uri))
            .build();
        decision.use_with_policies(&policies);
        true
    });

    // Always inject Shorts helper (next/stuck/ended). The heavier remount
    // path is gated inside JS when WebKit < 2.54 or when a Short is stuck.
    let script = UserScript::new(SHORTS_FORCE_PLAY_JS)
        .at(InjectionTime::DocumentEnd)
        .frames(Frames::All);
    let _ = page.add_user_script(&script);
}

/// Shorts feed helper: force-play, remount black-while-playing (bug 320588),
/// nudge advance when `ended` never fires, expose `asxSkipShort`.
const SHORTS_FORCE_PLAY_JS: &str = r#"(function(){
  if (window.__asxShortsFix) return;
  window.__asxShortsFix = true;

  function onShortsPage() {
    try {
      if (/\/shorts\//i.test(location.pathname)) return true;
    } catch (_) {}
    return !!document.querySelector(
      'ytd-shorts, ytd-reel-video-renderer, ytd-reel-watch-model, [is-shorts]'
    );
  }

  function isShortsHost(el) {
    if (onShortsPage()) return true;
    return !!(el && el.closest && el.closest(
      'ytd-reel-video-renderer, ytd-reel-watch-model, ytd-shorts, ytd-rich-item-renderer, [is-shorts], [class*="shorts"]'
    ));
  }

  function inViewport(v) {
    const rect = v.getBoundingClientRect();
    return rect.top < window.innerHeight && rect.bottom > 0
      && rect.height > 40 && rect.width > 40;
  }

  function remount(v) {
    const src = v.currentSrc || v.src;
    if (!src) return;
    const t = v.currentTime || 0;
    try {
      v.pause();
    } catch (_) {}
    v.removeAttribute('src');
    v.src = src;
    v.load();
    v.muted = true;
    const resume = () => {
      try { if (t > 0.25) v.currentTime = t; } catch (_) {}
      v.play().catch(() => {});
    };
    v.addEventListener('loadeddata', resume, { once: true });
    setTimeout(resume, 400);
  }

  function advanceShort() {
    if (typeof window.asxSkipShort === 'function') {
      window.asxSkipShort();
      return;
    }
    const feed = document.querySelector(
      '#shorts-container, [class*="shorts-feed"], [role="feed"], #contents'
    );
    const before = document.querySelector('video');
    if (feed) feed.scrollBy({ top: window.innerHeight, behavior: 'instant' });
    setTimeout(() => {
      const after = document.querySelector('video');
      if (!before || !after || before === after) {
        (after || before || document.body).dispatchEvent(
          new WheelEvent('wheel', { deltaY: 800, bubbles: true, cancelable: true })
        );
      }
    }, 350);
  }

  window.asxSkipShort = function() {
    const feed = document.querySelector(
      '#shorts-container, [class*="shorts-feed"], [role="feed"], ytd-reel-video-renderer, #contents'
    );
    const before = document.querySelector('video');
    if (feed) {
      feed.scrollBy({ top: window.innerHeight, behavior: 'instant' });
    }
    setTimeout(() => {
      const after = document.querySelector('video');
      if (!before || !after || before === after) {
        (after || before || document.body).dispatchEvent(
          new WheelEvent('wheel', { deltaY: 800, bubbles: true, cancelable: true })
        );
      }
    }, 350);
  };

  function wireAdvance(v) {
    if (v.__asxAdvanceWired) return;
    v.__asxAdvanceWired = true;
    v.addEventListener('ended', () => {
      if (!isShortsHost(v) || !inViewport(v)) return;
      // Let YouTube handle first; if still same video shortly, nudge.
      const before = v;
      setTimeout(() => {
        const cur = document.querySelector('video');
        if (cur === before && (cur.ended || cur.paused)) advanceShort();
      }, 500);
    });
    v.addEventListener('timeupdate', () => {
      if (!isShortsHost(v) || !inViewport(v)) return;
      if (!v.duration || !isFinite(v.duration) || v.duration < 1) return;
      // GStreamer sometimes never fires ended near the tail.
      if (v.currentTime >= v.duration - 0.35 && !v.__asxNearEnd) {
        v.__asxNearEnd = true;
        setTimeout(() => {
          if (!isShortsHost(v) || !inViewport(v)) { v.__asxNearEnd = false; return; }
          if (v.ended || v.paused || v.currentTime >= v.duration - 0.1) {
            const still = document.querySelector('video');
            if (still === v) advanceShort();
          }
          v.__asxNearEnd = false;
        }, 600);
      }
      if (v.currentTime < v.duration * 0.5) v.__asxNearEnd = false;
    });
  }

  let lastCheck = 0;
  function forcePlayVisibleVideos() {
    const now = Date.now();
    if (now - lastCheck < 700) return;
    lastCheck = now;
    const videos = document.querySelectorAll('video');
    for (const v of videos) {
      if (!isShortsHost(v)) continue;
      if (!inViewport(v)) continue;
      wireAdvance(v);

      // Black-while-"playing": audio/clock moves but no video layer (320588).
      if (!v.paused && !v.ended) {
        const t = v.currentTime;
        const noLayer = (v.videoWidth === 0 && v.readyState >= 2) || v.error;
        const frozen = (typeof v.__asxLastT === 'number') && t === v.__asxLastT && t > 0.2;
        v.__asxLastT = t;
        if (noLayer) {
          remount(v);
          continue;
        }
        if (frozen) {
          v.__asxStuck = (v.__asxStuck || 0) + 1;
          if (v.__asxStuck >= 3) {
            v.__asxStuck = 0;
            remount(v);
          }
        } else {
          v.__asxStuck = 0;
        }
        continue;
      }

      // Paused / ended in view → try play (mute retry for autoplay gate).
      if (v.ended) continue;
      v.play().catch(() => {
        v.muted = true;
        v.play().catch(() => {});
      });
    }
  }

  let scrollTicking = false;
  window.addEventListener('scroll', () => {
    if (scrollTicking) return;
    scrollTicking = true;
    requestAnimationFrame(() => {
      forcePlayVisibleVideos();
      scrollTicking = false;
    });
  }, { passive: true });
  // Shorts often scroll an inner container, not window.
  document.addEventListener('scroll', () => {
    if (scrollTicking) return;
    scrollTicking = true;
    requestAnimationFrame(() => {
      forcePlayVisibleVideos();
      scrollTicking = false;
    });
  }, { passive: true, capture: true });
  setInterval(forcePlayVisibleVideos, 1500);

  // Stuck play button: readyState 0 / error → remount on click.
  document.addEventListener('click', (e) => {
    const video = e.target && e.target.closest ? e.target.closest('video') : null;
    if (!video || !isShortsHost(video)) return;
    if (video.readyState !== 0 && !video.error && video.videoWidth > 0) return;
    e.preventDefault();
    e.stopPropagation();
    remount(video);
  }, true);
})();"#;
