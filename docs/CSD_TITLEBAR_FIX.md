# GTK4 Client-Side Decorations (CSD) Titlebar Fix

**Problem:** Titlebar minimize/maximize/close buttons are invisible (black-on-black).

**Root cause:** LXQt's window manager draws the titlebar, not GTK4. GTK_CSD=0 is set system-wide by LXQt, preventing GTK4 from drawing its own decorations.

## Solution: Enable GTK4 CSD for ASX Satellite

### Step 1: Disable LXQt's hard CSD block

Edit or create `~/.config/lxqt/lxqt-session.conf`:

```ini
[General]
GTK_CSD=1
```

Or set it globally for the LXQt session by adding to ~/.profile or ~/.bashrc:

```bash
export GTK_CSD=1
```

Then log out and log back in.

### Step 2: Restart ASX Satellite

The app now has:
- GTK4 Client-Side Decorations enabled
- Alison Scorpion titlebar colors (cosmic black #0A0809, universe purple #A78BFA buttons)
- Hover/active states in champagne gold #C8A35A and teal #22D3EE

## Verification

Launch the app and check:

```bash
WINDOW_ID=$(xdotool search --name "Alison Scorpion" getactivewindow)
xprop -id $WINDOW_ID _GTK_FRAME_EXTENTS
```

If `_GTK_FRAME_EXTENTS` appears, CSD is active and the buttons should be visible.

## Why This Is Needed

GTK4 CSS cannot style LXQt-drawn decorations. The titlebar buttons are drawn by LXQt's window manager, not by GTK. To use our purple-themed buttons, GTK4 must draw the titlebar itself — which requires CSD to be enabled.

## Troubleshooting

**Buttons still invisible after enabling GTK_CSD=1:**
- Confirm GTK_CSD=1 is set: `echo $GTK_CSD`
- Restart X session or reboot (session-level env vars may be cached)
- Check LXQt window manager configuration: `lxqt-config-appearance`

**Other UI elements break after enabling CSD:**
- Revert: `export GTK_CSD=0` and restart session
- File an issue on the GitHub repo with the broken UI descriptions
