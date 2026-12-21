/* SPDX-License-Identifier: MPL-2.0 */
/*
 * thief_mousefix: exact 1:1 mouse turning for Thief: The Dark Project Remastered (Steam 4200960).
 *
 * Two ways start this DLL, whichever comes first; it patches the game in memory once and pins itself:
 * - At game start: the mod's dxgi.dll (loader.c) sits in the game folder, the game imports dxgi.dll,
 *   and the loader calls MousefixStart. This makes the menu changes below work in the main menu.
 * - At the first mission: the mod package's dbmods/thief_mousefix.dml says #script "thief_mousefix",
 *   so the engine loads thief_mousefix-windows-x86_64.dll from the game folder as a script module
 *   (with no script classes). This covers setups where dxgi.dll cannot load, such as another mod's
 *   dxgi.dll in its place or Proton with WineD3D. (The engine only loads modules from the game folder,
 *   so the DLL ships next to the package.)
 * Every patch site must still hold the expected bytes, otherwise nothing is changed.
 * thief_mousefix.log next to the DLL says "active" or why not, and holds what a bug report needs: how
 * the mod started, the Windows, game and SDL versions, the bytes found where a patch site differs,
 * the menu documents opened, a summary each second the mouse moves, and the non-Windows modules
 * loaded (overlays and other hooks). The menu fields log what was typed into the game's kexengine.log.
 *
 * The stock path loses mouse motion in three places, all fixed here:
 * 1. SDL3 reads raw mouse input with GetRawInputBuffer into a buffer it grows two packets at a time.
 *    When room for exactly one packet is left, Windows (and Wine, which copies it: see Wine's
 *    dlls/user32/tests/input.c) dequeues the next packet into the buffer but reports
 *    ERROR_INSUFFICIENT_BUFFER, and SDL drops that packet. The hook on SDL's import reports the
 *    packets such a call wrote.
 * 2. The binder takes the virtual cursor offset, clamped to half the window per frame. The mod feeds
 *    it the raw SDL deltas instead.
 * 3. Each frame's turn is truncated to whole 16-bit angle units (360/65536 deg). The mod rounds it and
 *    carries the remainder to the next frame (error stays under half a unit, 0.0028 deg).
 *
 * Field of View: the game's set_fov turns the option into zoom = 1 / tan(fov / 2): the option is the
 * horizontal FOV of a 4:3 view, and a 16:9 screen shows tan(h / 2) = 4/3 x tan(fov / 2) (103 shows
 * 118 degrees). The mod makes it zoom = 4/3 / tan(fov / 2), so the option is the horizontal FOV across
 * a 16:9 screen, as Overwatch counts it.
 *
 * Options menu: a mod package cannot replace menu files (only the game's own packages and the active
 * FM's folder can), so the module edits menu documents as the game opens them (kex RmlUi file
 * interface Open; Close frees the copy). The FOV slider moves in steps of 1 instead of 5, 60 to 135
 * (stock 120 showed 133 degrees), and the value boxes of Field of View and Mouse Sensitivity become
 * text fields: a click selects the value, type an exact one, Enter (or clicking elsewhere) applies it
 * through the slider (clamped to its range), the same way as dragging it; Escape restores the current
 * value. Keyboard and gamepad navigation still moves between the sliders only.
 *
 * Bow Aim Sensitivity (Options > Controls, a row of the module's own): while the bow is drawn and held
 * (its 'bowpull' mode) the game divides mouse turning by 4 (the mode sets head_speed 6144, and the turn
 * is divided by 0x6000 / head_speed). The module makes that turn the set fraction of the normal one:
 * 1 turns as with the bow down, 0.25 is stock. No game setting is behind the row, so the module writes
 * the current value into the document, and the slider's Lua hands each new value back by opening a
 * document named thief_mousefix:bow_aim_sensitivity=<value>, which the Open hook takes (RmlUi logs that it
 * could not open it). The value is kept in thief_mousefix.cfg next to the DLL.
 *
 * Mod Settings (Options > Controls > Mod Settings, a page the Open hook serves in place of a stock
 * document; changes come back the same way, as thief_mousefix:<key>=<value>, and go to the cfg):
 * - Bow: Bow Aim Toggle (a click draws, the next one shoots), Block Cancels Bow (the Bow script
 *   service's AbortAttack: no shot, the arrow is kept), and the zoom. The module replaces the bow zoom
 *   update: Options > Game > Bow Zoom still turns the automatic zoom on (after the set delay), the
 *   +mousefix_zoom key (a row of Keyboard Bindings) zooms at once while it is held, either way only
 *   with the bow fully drawn, at the stock 1.5 per second up to the set maximum. Bow Zoom Sens
 *   Scaling, Focal Length (0% MDH): the zoom multiplies the projection's focal length (the view's
 *   1 / tan(fov / 2) times camera[1], seen at 0x140572299), so tan(zoomed fov / 2) = tan(fov / 2) /
 *   zoom, and the turn is divided by the zoom, on top of Bow Aim Sensitivity.
 * - Sword: swings and blocks set head_speed 0x3000 (turn / 2), which Sword Turn Slowdown Off undoes
 *   in the turn hook; Block Toggle (a press blocks until the next press or an attack).
 * - Lean Toggle (another lean key switches straight to that lean), Creep Toggle, Auto Bunny Hop
 *   (jump held: jump again on landing; Mantle While Hopping Off stops holding jump for mantles).
 *   Thief 2 Speed Tiers, Walk by Default: the forward key (+walkfast, forward 4) walks (forward 2, 5.5),
 *   and the Run / Walk key (+runon, a Keyboard Bindings row) doubles that to 11 and Creep halves it, as
 *   Thief 2's own binds do (Thief 2's speed code is the same: 5.5 x 2 or x 0.5); back and sidestep stay
 *   fast, as there. A gamepad stick (+joyforward) gets the same: forward is halved unless Run is held.
 *   Run by Default: forward stays 11 as in Thief 1, the Run / Walk key walks (5.5), Creep gives 2.75.
 * - Rope/Ladder Safe Detach (+mousefix_detach, a Keyboard Bindings row): lets go of a rope or ladder
 *   the way crouch does with crouch_unmount set (the climb break with no push), and for 0.4 s the
 *   player cannot grab a rope or ladder again (the grab check returns "none").
 * - HUD: a crosshair (eight styles; dim, bright on what can be used, like the
 *   stock one) with a Bow Draw Indicator, a speed readout, Toggle Indicators (mousefix_toggle_state,
 *   see tell_toggles), a Loot Tracker (with the mission's loot goal) and a Ghost / Alert readout, at a
 *   HUD Position and HUD Scale, drawn by the package's sq_scripts/thief_mousefix.nut from Dark config
 *   variables the module sets (mousefix_*). The crosshair and the bow indicator need Remastered Graphics.
 * - Skip Intro Logos, Skip Intro Movie: the two checks the game's own -skipmovies makes at startup, for
 *   the logos and for the intro, are patched; the main menu's Intro and the mission movies still play.
 * - Reset to Defaults on the Mod Settings page; settings are also written when the game quits
 *   (SDL_Quit, else DLL_PROCESS_DETACH) if a change is still waiting for its half second.
 *
 * Key bindings pages: a click on the footer's Reset Bind, Clear Bind or Binding ran the Controls page's
 * Revert (Mouse Sensitivity 3, Vertical Scale 1, ...), so the footer takes no clicks there. A key that
 * another action uses shows that action and needs a second press (capture_key). The module's commands
 * have default keys (set_default_keys).
 *
 * The toggles wrap the game's command handlers in its static command tables and the module registers
 * its own command; the engine copies those tables when it sets up input, before the first mission, so
 * these, the default keys and the skipped startup videos need the dxgi.dll start.
 *
 * Finding the game: the module looks every piece of code it patches, calls or reads the data of by a
 * byte signature (signatures.inc, made by tools/make_signatures.py), each of which must match exactly
 * once in .text; addresses of data come from the RIP-relative operands inside the matched code and must
 * land in a data section, and offsets in the game's structures from that code too. If a signature for the mouse fix fails, nothing is patched; if one for the
 * gameplay options fails, only those stay off. The log names each one that failed.
 */
#include <windows.h>
#include <tlhelp32.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MOUSEFIX_VERSION "3.7.1"
#define BOW_PULL_SPEED 6144           /* turn / 4 while the bow is drawn */
#define SWORD_SPEED 0x3000            /* turn / 2 while the sword swings or blocks */
#define SETTING_DOC "thief_mousefix:" /* document name the menu opens for a change, then key=value */
#define MOD_PAGE "options_mousefix.rml" /* the Mod Settings page, served from a stock page of the same length */
#define MOD_PAGE_FROM "options_controls.rml"
#define CROSSHAIR_PAGE "options_crosshair.rml" /* the Crosshair page, from Mod Settings; served the same way */
#define CROSSHAIR_PAGE_FROM "options_oummbinds.rml"
#define STALE_MS 250                 /* polling gaps / unconsumed deltas older than this are not look input */
#define BOW_READY 0.15f /* the draw a release shoots from; below, the arrow goes back (0x140455f11: > 0.15) */
#define REGRAB_MS 400   /* after Safe Detach, no rope or ladder grab for this long */
#define CONFIRM_MS 400  /* a key in use: a second press sooner than this (a wheel notch) does not replace */

/* The game's code and data, found at startup (see "Finding the game" above). */
typedef struct {
    const char *name;
    /* at -1: the signature is the place. len > 4: the instruction at +at, rel32 at +disp. len 4 or 1: the
       offset of a field, in the instruction at +at, that many bytes at +disp. */
    int at, disp, len;
    DWORD known;       /* the RVA (or offset) in Steam build 27330325, for the log */
    const char *sig;   /* hex bytes, ?? for any */
} Signature;
#include "signatures.inc"
#define SIG_FIRST_OPTION SIG_SETUP_INPUT_CALL /* before: the mouse fix, FOV and menu; from here: options */
static BYTE *sig_at[SIG_COUNT]; /* where each signature matched */
static DWORD sig_rva[SIG_COUNT]; /* the RVA it gives (its operand's target, or where it matched), or the offset */
static DWORD bow_vtbl_rva;       /* found by the slots it holds, IsEquipped [7] and AbortAttack [10] */
#define G_PLAYER sig_rva[SIG_PLAYER]           /* int: the player object */
#define G_PLAYER_MODE sig_rva[SIG_PLAYER_MODE] /* BYTE *: the player's mode, MODE_SIZE bytes; its fields: */
#define MODE_SIZE sig_rva[SIG_MODE_SIZE]       /* what the game allocates for it (0x54) */
#define MODE_JUMP sig_rva[SIG_MODE_JUMP]       /* BYTE: jump held, as far as mantling goes (0x4b) */
#define MODE_SLOW sig_rva[SIG_MODE_SLOW]       /* BYTE: half or double speed (0x4c) */
#define MODE_FAST sig_rva[SIG_MODE_FAST]       /* BYTE: double (0x4d) */
#define MODE_LEANING sig_rva[SIG_MODE_LEANING] /* BYTE: leaning (0x4e) */
#define G_BOW_ATTACK sig_rva[SIG_BOW_ATTACK]   /* int: a bow attack (draw or hold) is on */
#define G_SWORD_OUT sig_rva[SIG_SWORD_OUT]     /* int: sword equipped */
#define G_BLOCK_QUEUED sig_rva[SIG_BLOCK_QUEUED] /* int: block pressed before the sword was ready */
#define G_BLOCKING sig_rva[SIG_BLOCKING]       /* int */
#define G_BOW_ZOOM_ON sig_rva[SIG_BOW_ZOOM_ON] /* int: Options > Game > Bow Zoom */
#define G_BOW_ZOOM sig_rva[SIG_BOW_ZOOM]       /* float: the bow's zoom */
#define G_ARM_TIME sig_rva[SIG_ARM_TIME]       /* float: seconds into the arm motion (the hold, once drawn) */
#define G_CAMERA sig_rva[SIG_CAMERA]           /* float *: [1] is the zoom the bow multiplies the view by */
#define G_NOW_MS sig_rva[SIG_NOW_MS]           /* unsigned: game time, ms */
#define G_ZOOM_OUT_START sig_rva[SIG_ZOOM_OUT_START] /* float: G_NOW_MS when the zoom-out began, 0 before */
#define G_ZOOM_OUT_FROM sig_rva[SIG_ZOOM_OUT_FROM]   /* float: the zoom it began from */
#define G_BOW_SERVICE sig_rva[SIG_BOW_SERVICE] /* the Bow script service: vtable [7] IsEquipped, [10] Abort */
#define G_BINDER sig_rva[SIG_BINDER]           /* the input binder; its vtable [22] registers a command table */
#define G_CLIMBING sig_rva[SIG_CLIMBING]       /* int: the player holds a rope or ladder, as of the last climb state */
#define G_INPUT_LOCK sig_rva[SIG_INPUT_LOCK]   /* int: movement commands are ignored (the game's own check) */
#define G_BIND_ROW sig_rva[SIG_BIND_ROW]       /* the key binding row (element) waiting for a key, or NULL */
#define G_BIND_STARTED sig_rva[SIG_BIND_STARTED] /* double: when it began to wait */
#define G_CREEP_HELD sig_rva[SIG_CREEP_HELD]   /* int: creepon is on, as of the last press or release */
#define CLIMB_STATE_LEN 0xb6                   /* the function's length in build 27330325 (.pdata) */

enum { SITE_POLL, SITE_AXIS_X, SITE_AXIS_Y, SITE_TURN, SITE_FOV, SITE_COUNT };

__attribute__((used)) const double fov_zoom_scale = 4.0 / 3.0;

/* Menu rows the module edits: the stock slider tag, its replacement, and the stock value box (which
   is removed: the text field takes its place, outside the slider so the slider's arrow keys and
   clicks stay its own). A row is edited only if both stock strings are found. */
#define FIELD(slider, value)                                                                           \
    "<input type=\"text\" class=\"mousefix_value\" maxlength=\"9\" data-slider=\"" slider "\" " value  \
    " onfocus=\"mousefix.focus(element)\" onkeydown=\"mousefix.key(event, element)\" "                 \
    "onblur=\"mousefix.apply(element)\"/>"
#define VALUE_FIELD(var) FIELD(var, "data-attr-value=\"" var "\"")
#define FOV_SLIDER(max, step)                                                                          \
    "<kex_range data-value=\"fov\" id=\"fov\" min=\"60.0\" max=\"" max "\" step=\"" step "\">"
#define SENS_SLIDER                                                                                    \
    "<kex_range data-value=\"mouse_sensitivity\" id=\"mouse_sensitivity\" min=\"0.25\" max=\"16\" "    \
    "step=\"0.25\">"
static const struct {
    const char *slider, *new_slider, *value_box;
} menu_rows[] = {
    {FOV_SLIDER("120.0", "5"), VALUE_FIELD("fov") FOV_SLIDER("135.0", "1"),
     "<kex_range_value>{{ fov }}</kex_range_value>"},
    {SENS_SLIDER, VALUE_FIELD("mouse_sensitivity") SENS_SLIDER,
     "<kex_range_value>{{ mouse_sensitivity }}</kex_range_value>"},
};
/* Bow Aim Sensitivity goes before Invert Mouse; a printf format of value, min, max, value. */
#define BOW_ROW_BEFORE "<label class=\"hide_nomouse\" for=\"mouse_invert\">"
#define BOW_ROW                                                                                        \
    "<label class=\"hide_nomouse\" for=\"mousefix_bow_aim\">\n"                                        \
    "<kex_label>Bow Aim Sensitivity</kex_label>\n"                                                     \
    FIELD("mousefix_bow_aim", "id=\"mousefix_bow_aim_value\" value=\"%s\"") "\n"                       \
    "<kex_range id=\"mousefix_bow_aim\" min=\"%g\" max=\"%g\" step=\"0.05\" value=\"%s\" "             \
    "onchange=\"mousefix.set(event, element, 'bow_aim_sensitivity')\"></kex_range>\n"                  \
    "</label>\n"
/* The way to the Mod Settings page goes first on the Controls page, the Bow Zoom key after Use Weapon
   on the Keyboard Bindings page. */
#define MOD_LINK_BEFORE "<options_header class=\"hide_nokbm\">"
#define MOD_LINK                                                                                       \
    "<options_header>thief_mousefix</options_header>\n"                                                \
    "<options_link onclick=\"kex.push_menu('" MOD_PAGE "')\">Mod Settings</options_link>\n"
#define ZOOM_BIND_BEFORE "<shock2_bind filter=\"kbm\" label=\"$bind:use_item\""
#define ZOOM_BIND                                                                                      \
    "<shock2_bind filter=\"kbm\" label=\"Bow Zoom (thief_mousefix)\" command=\"+mousefix_zoom\" />\n"           \
    "<shock2_bind filter=\"kbm\" label=\"Rope/Ladder Safe Detach (thief_mousefix)\" "                           \
    "command=\"+mousefix_detach\" />\n"                                                                     \
    "<shock2_bind filter=\"kbm\" label=\"Run / Walk (thief_mousefix: Speed Tiers)\" command=\"+runon\" />\n"
/* Key binding pages. The stock footer's Reset Bind, Clear Bind and Binding run the Controls page's Revert
   when clicked (Mouse Sensitivity 3, Vertical Scale 1, no inversion, stick settings) and change no key:
   they only show keys here. A row without a key shows an empty key. */
#define BINDS_AFTER "<link type=\"text/rcss\" href=\"rcss/binds.rcss\" />"
#define BINDS_STYLE                                                                                    \
    "\n<style>\n"                                                                                      \
    "menu_action.binds:not(.remains_right) { pointer-events: none; }\n"                                \
    "shock2_bindbuttons:empty { width: 24dp; height: 34dp; margin-top: 18dp;"                           \
    " border: 2dp #696969; border-radius: 6dp; }\n"                                                    \
    "</style>"
/* Goes before </head> of an edited page. The field looks like the stock value box (options.rcss
   kex_range_value). The Lua shows values the way the menu formats floats (%.3f without trailing
   zeros); it has no '<' or '&', which the document parser would take for markup. */
static const char menu_head[] =
    "<style>\n"
    "input.mousefix_value { display: block; width: 90dp; height: 40dp; margin-top: 16dp;"
    " margin-right: 12dp; border: 1dp var(--button-color); border-radius: 8dp;"
    " color: var(--widget-color); text-align: center; line-height: 40dp; cursor: text; }\n"
    "input.mousefix_value:focus { border-color: var(--button-focus-color); }\n"
    "</style>\n"
    "<script>\n"
    "mousefix = {}\n"
    "function mousefix.text(v)\n"
    "    return (string.format('%.3f', v):gsub('%.?0+$', ''))\n"
    "end\n"
    "function mousefix.slider(field)\n"
    "    return field.owner_document:GetElementById(field:GetAttribute('data-slider'))\n"
    "end\n"
    "function mousefix.log(text)\n" /* into kexengine.log, as [rmlui]; never stops the caller */
    "    pcall(function() Log.Message(Log.logtype.always, 'thief_mousefix: ' .. text) end)\n"
    "end\n"
    /* Each row is a <label for=slider>, and RmlUi's label turns a click on any other child into a
       click on its slider and focuses that: a capture listener on the document stops clicks on the
       fields before the label sees them. The click that focuses a field selects its text. */
    "function mousefix.focus(field)\n"
    "    mousefix.fresh = true\n"
    "    mousefix.log(field:GetAttribute('data-slider') .. ' field focused')\n"
    "    local doc = field.owner_document\n"
    "    if doc:HasAttribute('data-mousefix') then return end\n"
    "    doc:SetAttribute('data-mousefix', '1')\n"
    "    doc:AddEventListener('click', function(event)\n"
    "        local target = event.target_element\n"
    "        if target and target:IsClassSet('mousefix_value') then\n"
    "            event:StopPropagation()\n"
    "            if mousefix.fresh then\n"
    "                mousefix.fresh = false\n"
    "                Element.As.ElementFormControlInput(target):Select()\n"
    "            end\n"
    "        end\n"
    "    end, true)\n"
    "end\n"
    "function mousefix.apply(field)\n"
    "    mousefix.fresh = false\n"
    "    local slider = mousefix.slider(field)\n"
    "    local typed = tostring(field:GetAttribute('value'))\n"
    "    local v = tonumber((string.gsub(typed, ',', '.')))\n"
    "    if v then\n"
    "        v = math.max(tonumber(slider:GetAttribute('min')), math.min(tonumber(slider:GetAttribute('max')), v))\n"
    "        slider:SetAttribute('value', mousefix.text(v))\n"
    "    else\n"
    "        v = tonumber(slider:GetAttribute('value'))\n"
    "    end\n"
    "    field:SetAttribute('value', mousefix.text(v))\n"
    "    mousefix.log(field:GetAttribute('data-slider') .. ': typed ' .. typed .. ', slider '"
    " .. tostring(slider:GetAttribute('value')))\n"
    "end\n"
    "function mousefix.key(event, field)\n"
    "    local key = event.parameters['key_identifier']\n"
    "    if key == rmlui.key_identifier['RETURN'] or key == rmlui.key_identifier['NUMPADENTER'] then\n"
    "        field:Blur()\n"
    "    elseif key == rmlui.key_identifier['ESCAPE'] then\n"
    "        field:SetAttribute('value', mousefix.text(tonumber(mousefix.slider(field):GetAttribute('value'))))\n"
    "        field:Blur()\n"
    "    end\n"
    "    event:StopPropagation()\n" /* keep Backspace (Revert page) and Page Up/Down from the page */
    "end\n"
    /* A control of a module setting (slider, checkbox or carousel) changed: show the value in the
       slider's field (id + '_value') and hand it to the module (see SETTING_DOC). */
    "function mousefix.set(event, control, key)\n"
    "    local v = event.parameters['value']\n"
    "    if v == nil then v = control:GetAttribute('value') end\n"
    "    if v == true then v = 1 elseif v == false then v = 0 end\n"
    "    v = tonumber(v)\n"
    "    if not v then\n"
    "        mousefix.log(key .. ': no value')\n"
    "        return\n"
    "    end\n"
    "    local text = mousefix.text(v)\n"
    "    local doc = control.owner_document\n"
    "    mousefix.cfg[key] = v\n"
    "    mousefix.preview(doc)\n"
    "    local field = doc:GetElementById(control:GetAttribute('id') .. '_value')\n"
    "    if field then field:SetAttribute('value', text) end\n"
    "    local ok, err = pcall(function()\n"
    "        local context = doc.context or rmlui.contexts[0]\n"
    "        context:LoadDocument('" SETTING_DOC "' .. key .. '=' .. text)\n"
    "    end)\n"
    "    mousefix.log(key .. ' ' .. text .. (ok and '' or ', not sent: ' .. tostring(err)))\n"
    "end\n"
    /* The Mod Settings page has no stock settings, but the stock key handler (options.lua, on the
       template's body, whose attributes also replace the page's own onload) reverts the page the menu
       came from, Controls, on Backspace or pad Y: wrap it. This script runs after the template's
       options.lua, which starts over (options = {}) on each options page load; the stock handler kept
       there is never wrapped twice. On other pages the wrapper only passes keys on. */
    /* Reset to Defaults: the module resets, then the page loads anew with the values. */
    "function mousefix.reset(element)\n"
    "    local ok, err = pcall(function()\n"
    "        local context = element.owner_document.context or rmlui.contexts[0]\n"
    "        context:LoadDocument('" SETTING_DOC "reset=1')\n"
    "    end)\n"
    "    mousefix.log('reset' .. (ok and '' or ', not sent: ' .. tostring(err)))\n"
    "    if ok then kex.swap_menu('" MOD_PAGE "') end\n"
    "end\n"
    /* The Crosshair page's preview: the crosshair the HUD script draws (sq_scripts/thief_mousefix.nut,
       Crosshair; keep the two the same) at its size on screen (480 HUD units to the height), idle and on
       what can be used, each over a dark and a light half. shape gives HUD units around the center:
       bars (x, y, w, h), 1 px lines (x0, y0, x1, y1), 1 px circles (radius), and the outline's bars and
       circles. */
    "mousefix.cfg = {}\n"
    "function mousefix.shape(c, hl)\n"
    "    local st, s, g, t, o = c.crosshair, c.crosshair_size, c.crosshair_gap, c.crosshair_thickness, c.crosshair_outline\n"
    "    local d, grow = c.crosshair_dot_size, 0\n"
    "    local sh = {rects = {}, lines = {}, rings = {}, orects = {}, orings = {}}\n"
    "    if hl and c.crosshair_highlight == 2 then grow = 2 end\n"
    "    g = g + grow\n"
    "    if d == 0 then d = math.max(t, 1) end\n"
    "    local function bar(x0, y0, x1, y1)\n"
    "        if t == 0 then table.insert(sh.lines, {x0, y0, x1, y1})\n"
    "        elseif y0 == y1 then table.insert(sh.rects, {x0, y0, x1 - x0, t})\n"
    "        else table.insert(sh.rects, {x0, y0, t, y1 - y0}) end\n"
    "    end\n"
    "    local m = -math.floor(t / 2)\n"
    "    if st == 2 or st == 3 or st == 6 or st == 7 then\n"
    "        bar(m + t + g, m, m + t + g + s, m)\n"
    "        bar(m - g - s, m, m - g, m)\n"
    "        bar(m, m + t + g, m, m + t + g + s)\n"
    "        if st == 2 or st == 3 then bar(m, m - g - s, m, m - g) end\n"
    "    elseif st == 4 or st == 5 then\n"
    "        table.insert(sh.rings, s + grow)\n"
    "    elseif st == 8 then\n"
    "        local l = math.max(1, math.floor(s / 3))\n"
    "        bar(-g - t, -s, -g - t, s + t)\n"
    "        bar(-g - t, -s, -g + l, -s)\n"
    "        bar(-g - t, s, -g + l, s)\n"
    "        bar(g, -s, g, s + t)\n"
    "        bar(g - l, -s, g + t, -s)\n"
    "        bar(g - l, s, g + t, s)\n"
    "    end\n"
    "    if st == 1 or st == 3 or st == 5 or st == 7 then\n"
    "        local h = -math.floor(d / 2)\n"
    "        table.insert(sh.rects, {h, h, d, d})\n"
    "    end\n"
    "    if o == 0 then return sh end\n"
    "    for _, q in ipairs(sh.rects) do table.insert(sh.orects, {q[1] - o, q[2] - o, q[3] + 2 * o, q[4] + 2 * o}) end\n"
    "    for _, q in ipairs(sh.lines) do\n"
    "        table.insert(sh.orects, {math.min(q[1], q[3]) - o, math.min(q[2], q[4]) - o,\n"
    "            math.abs(q[3] - q[1]) + 2 * o + 1, math.abs(q[4] - q[2]) + 2 * o + 1})\n"
    "    end\n"
    "    for _, r in ipairs(sh.rings) do\n"
    "        for j = 1, o do\n"
    "            if r - j > 0 then table.insert(sh.orings, r - j) end\n"
    "            table.insert(sh.orings, r + j)\n"
    "        end\n"
    "    end\n"
    "    return sh\n"
    "end\n"
    "function mousefix.div(doc, parent, x, y, w, h, bg)\n"
    "    local e = parent:AppendChild(doc:CreateElement('div'))\n"
    "    e.style.position = 'absolute'\n"
    "    e.style.left = x .. 'px'\n"
    "    e.style.top = y .. 'px'\n"
    "    e.style.width = w .. 'px'\n"
    "    e.style.height = h .. 'px'\n"
    "    if bg then e.style['background-color'] = bg end\n"
    "    return e\n"
    "end\n"
    "function mousefix.preview(doc)\n"
    "    local box = doc:GetElementById('mf_preview')\n"
    "    if not box then return end\n"
    "    local ok, err = pcall(function()\n"
    "        local c, k, size = mousefix.cfg, 3, 80\n"
    "        pcall(function() k = doc.context.dimensions.y / 480 end)\n"
    "        local w = math.floor(size * k + 0.5)\n"
    "        local half = math.floor(w / 2)\n"
    "        local function p(u) return half + math.floor(u * k + 0.5) end\n"
    "        box.inner_rml = ''\n"
    "        box.style.height = (w + 48) .. 'px'\n"
    "        for n = 0, 1 do\n"
    "            local hl = n == 1\n"
    "            local col = mousefix.colors[c.crosshair_color + 1]\n"
    "            if hl and c.crosshair_highlight ~= 0 then col = mousefix.colors[c.crosshair_highlight_color + 1] end\n"
    "            local x = n * (w + 32)\n"
    "            local frame = mousefix.div(doc, box, x, 0, w, w, '#1c1c1c')\n"
    "            mousefix.div(doc, frame, half, 0, w - half, w, '#b4b4b4')\n"
    "            local cap = mousefix.div(doc, box, x, w + 6, w, 36)\n"
    "            cap.style.color = '#c8c8c8'\n"
    "            cap.style['text-align'] = 'center'\n"
    "            cap.inner_rml = hl and 'Highlighted' or 'Idle'\n"
    "            if c.crosshair == 0 then cap.inner_rml = 'Original: the game' .. string.char(39) .. 's own' end\n"
    "            local layer = mousefix.div(doc, frame, 0, 0, w, w)\n"
    "            layer.style.opacity = tostring(c.crosshair_opacity / 100)\n"
    "            local sh = mousefix.shape(c, hl)\n"
    "            local function rect(q, color)\n"
    "                mousefix.div(doc, layer, p(q[1]), p(q[2]), p(q[1] + q[3]) - p(q[1]), p(q[2] + q[4]) - p(q[2]), color)\n"
    "            end\n"
    "            local function ring(r, color)\n"
    "                local e = mousefix.div(doc, layer, p(-r), p(-r), p(r) - p(-r), p(r) - p(-r))\n"
    "                e.style.border = '1px ' .. color\n"
    "                e.style['border-radius'] = math.floor(r * k + 0.5) .. 'px'\n"
    "            end\n"
    "            for _, q in ipairs(sh.orects) do rect(q, '#000000') end\n"
    "            for _, r in ipairs(sh.orings) do ring(r, '#000000') end\n"
    "            for _, r in ipairs(sh.rings) do ring(r, col) end\n"
    "            for _, q in ipairs(sh.lines) do\n"
    "                mousefix.div(doc, layer, p(q[1]), p(q[2]), p(q[3]) - p(q[1]) + 1, p(q[4]) - p(q[2]) + 1, col)\n"
    "            end\n"
    "            for _, q in ipairs(sh.rects) do rect(q, col) end\n"
    "        end\n"
    "    end)\n"
    "    if not ok then mousefix.log('preview: ' .. tostring(err)) end\n"
    "end\n"
    "function mousefix.page()\n"
    "    if not (options and options.on_keydown) then return end\n"
    "    local show = options.mousefix_show or options.on_show\n"
    "    options.mousefix_show = show\n"
    "    function options.on_show(doc)\n"
    "        if show then show(doc) end\n"
    "        mousefix.preview(doc)\n"
    "    end\n"
    "    local stock = options.mousefix_stock or options.on_keydown\n"
    "    options.mousefix_stock = stock\n"
    "    function options.on_keydown(event)\n"
    "        local key = event.parameters['key_identifier']\n"
    "        if (key == rmlui.key_identifier['BACK'] or key == rmlui.key_identifier['JOY_FACE_UP'])"
    " and (string.find(kex.get_document_path() or '', '" MOD_PAGE "', 1, true)"
    " or string.find(kex.get_document_path() or '', '" CROSSHAIR_PAGE "', 1, true)) then\n"
    "            mousefix.log('Revert key ignored on a thief_mousefix page')\n"
    "            return\n"
    "        end\n"
    "        return stock(event)\n"
    "    end\n"
    "end\n"
    "mousefix.page()\n"
    "</script>\n";
#define MENU_ROWS (sizeof menu_rows / sizeof *menu_rows)

/* The mouse fix's patch sites: KEX mouse poll, call *[SDL_GetRelativeMouseState]; binder mouse_axisx,
   xmm0 = (float)((short)di - r14d / 2); mouse_axisy, the same from r15w, r12d; player turn, si +=
   trunc(xmm3 / 180.0), bx -= trunc(xmm2 / 180.0); set_fov, xmm2 = 1.0, then zoom = xmm2 / tan(fov / 2). */
static const int site_sig[SITE_COUNT] = {SIG_POLL, SIG_AXIS_X, SIG_AXIS_Y, SIG_TURN, SIG_FOV};
static const BYTE site_len[SITE_COUNT] = {6, 17, 18, 28, 8};
static const char *const site_names[SITE_COUNT] = {"mouse poll", "look x", "look y", "turn", "set_fov"};

typedef unsigned int (*GetRelativeFn)(float *x, float *y);
typedef UINT(WINAPI *GetRawInputBufferFn)(PRAWINPUT data, PUINT size, UINT header_size);
typedef int (*MPrintfFn)(int flags, const char *fmt, ...); /* engine log; flags 0xa as stock modules use */

/* The kex RmlUi file handle (Open allocates it; Read, Seek, Tell and Length use only data, pos and len;
   Close releases owner and frees it) and the MSVC std::string the paths come in. */
typedef struct {
    const char *data;
    void *owner; /* shared_ptr control block of data */
    INT64 pos, len;
} MenuFile;
typedef struct {
    union {
        char buf[16];
        const char *ptr;
    } u;
    size_t size, cap;
} MsvcString;
typedef MenuFile *(*RmlOpenFn)(void *self, const MsvcString *path);
typedef void (*RmlCloseFn)(void *self, MenuFile *file);

static GetRelativeFn real_get_relative;
static RmlOpenFn real_rml_open;
static RmlCloseFn real_rml_close;
static GetRawInputBufferFn real_get_raw_input_buffer;
static SRWLOCK menu_lock = SRWLOCK_INIT;
static struct {
    MenuFile *file;
    char *text;
} edited_files[16]; /* open menu documents served from an edited copy, which Close frees */
static SRWLOCK lock = SRWLOCK_INIT;
static float acc[2];           /* raw counts not yet handed to the binder, per axis */
static LONGLONG acc_since[2];  /* QPC time of the oldest unconsumed delta, per axis */
static LONGLONG last_poll, last_motion;
static LONGLONG stale_ticks, idle_ticks;
static unsigned poll_seq, latched_seq[2]; /* frame number (one poll per frame) of latched[] */
static float latched[2];                  /* this frame's binder value, per axis */
static double carry[2];     /* yaw, pitch remainder in angle units */
static const int *head_speed;         /* the game's; the turn is divided by 0x6000 / head_speed */
static WCHAR cfg_path[32768];        /* thief_mousefix.cfg next to the DLL; no path is longer */

/* Settings, in thief_mousefix.cfg as "key value" lines. 3.2 wrote and read only bow_aim_sensitivity,
   from the first line, where it stays. Those with a script variable reach the HUD script as Dark
   config ints. */
enum {
    S_BOW_AIM, S_BOW_AIM_TOGGLE, S_BLOCK_CANCELS_BOW, S_ZOOM_DELAY, S_ZOOM_MAX, S_SWORD_SLOWDOWN,
    S_BLOCK_TOGGLE, S_LEAN_TOGGLE, S_CREEP_TOGGLE, S_BHOP, S_BHOP_MANTLE, S_CROSSHAIR, S_CH_SIZE, S_CH_GAP,
    S_CH_THICKNESS, S_CH_OPACITY, S_SPEED, S_TOGGLE_HUD, S_LOOT, S_CH_DOT, S_CH_COLOR, S_CH_HL_COLOR,
    S_CH_OUTLINE, S_CH_HL, S_ZOOM_SENS, S_SPEED_TIERS, S_HUD_POS, S_HUD_SCALE, S_GHOST, S_CH_BOW_DRAW,
    S_SKIP_LOGOS, S_SKIP_INTRO, S_KEYS_SET, S_COUNT
};
static struct {
    const char *key;
    double value, min, max; /* value starts as the default (the HUD script's Refresh repeats those it reads) */
    const char *script;
} settings[S_COUNT] = {
    [S_BOW_AIM] = {"bow_aim_sensitivity", 0.25, 0.1, 1, NULL}, /* turn with the bow drawn / normal */
    [S_BOW_AIM_TOGGLE] = {"bow_aim_toggle", 0, 0, 1, NULL},
    [S_BLOCK_CANCELS_BOW] = {"block_cancels_bow", 1, 0, 1, NULL},
    [S_ZOOM_DELAY] = {"bow_zoom_delay", 3, 0, 10, NULL}, /* seconds fully drawn before the auto zoom */
    [S_ZOOM_MAX] = {"bow_zoom_max", 3, 1, 5, NULL},
    [S_SWORD_SLOWDOWN] = {"sword_turn_slowdown", 1, 0, 1, NULL},
    [S_BLOCK_TOGGLE] = {"block_toggle", 0, 0, 1, NULL},
    [S_LEAN_TOGGLE] = {"lean_toggle", 0, 0, 1, NULL},
    [S_CREEP_TOGGLE] = {"creep_toggle", 0, 0, 1, NULL},
    [S_BHOP] = {"auto_bhop", 0, 0, 1, NULL},
    [S_BHOP_MANTLE] = {"bhop_mantle", 1, 0, 1, NULL},
    [S_CROSSHAIR] = {"crosshair", 0, 0, 8, "mousefix_crosshair"}, /* see crosshairs[] */
    [S_CH_SIZE] = {"crosshair_size", 4, 1, 20, "mousefix_ch_size"}, /* HUD units, 480 to the screen height */
    [S_CH_GAP] = {"crosshair_gap", 2, 0, 10, "mousefix_ch_gap"},
    [S_CH_THICKNESS] = {"crosshair_thickness", 0, 0, 3, "mousefix_ch_thickness"}, /* 0 = 1 px lines */
    [S_CH_OPACITY] = {"crosshair_opacity", 100, 10, 100, "mousefix_ch_opacity"},
    [S_SPEED] = {"speed_hud", 0, 0, 2, "mousefix_speed"}, /* off, horizontal, 3D */
    [S_TOGGLE_HUD] = {"toggle_indicators", 0, 0, 1, "mousefix_toggles"},
    [S_LOOT] = {"loot_tracker", 0, 0, 3, "mousefix_loot"}, /* off, found / total (3.5's on), found, remaining */
    [S_CH_DOT] = {"crosshair_dot_size", 0, 0, 6, "mousefix_ch_dot"}, /* 0: as wide as the lines */
    [S_CH_COLOR] = {"crosshair_color", 1, 0, 7, "mousefix_ch_color"}, /* see color_names[] */
    [S_CH_HL_COLOR] = {"crosshair_highlight_color", 0, 0, 7, "mousefix_ch_hl_color"},
    [S_CH_OUTLINE] = {"crosshair_outline", 0, 0, 2, "mousefix_ch_outline"}, /* dark border, HUD units */
    [S_CH_HL] = {"crosshair_highlight", 1, 0, 2, "mousefix_ch_hl"}, /* on what can be used: none, color, expand */
    [S_ZOOM_SENS] = {"bow_zoom_sens_scaling", 0, 0, 1, NULL}, /* off, focal length (0% MDH): turn / zoom */
    [S_SPEED_TIERS] = {"thief2_speed_tiers", 0, 0, 2, NULL}, /* off, walk by default, run by default */
    [S_HUD_POS] = {"hud_position", 0, 0, 4, "mousefix_hud_pos"}, /* default, top left, top right, bottom l, r */
    [S_HUD_SCALE] = {"hud_scale", 100, 50, 300, "mousefix_hud_scale"}, /* % of the text readouts */
    [S_GHOST] = {"ghost_hud", 0, 0, 1, "mousefix_ghost"},
    [S_CH_BOW_DRAW] = {"crosshair_bow_draw", 0, 0, 1, "mousefix_bow_draw"}, /* draw bar under the crosshair */
    [S_SKIP_LOGOS] = {"skip_intro_logos", 1, 0, 1, NULL},
    [S_SKIP_INTRO] = {"skip_intro_movie", 1, 0, 1, NULL},
    [S_KEYS_SET] = {"default_keys_set", 0, 0, 1, NULL}, /* set_default_keys ran: on no page, never reset */
};
/* Crosshair styles and colors; the HUD script and the preview's Lua (crosshair_page) draw them, with
   the same geometry and the same colors (intrface/mousefix_c<i>.png in the package for its bars). */
static const char *const crosshairs[] = {"Original", "Dot",          "Cross",         "Cross + Dot", "Circle",
                                         "Circle + Dot", "T-Shape", "T-Shape + Dot", "Brackets"};
static const char *const color_names[] = {"White", "Grey", "Green", "Cyan", "Yellow", "Red", "Magenta", "Orange"};
static const char *const color_rgb[] = {"#ffffff", "#969696", "#3cff3c", "#00dcff",
                                        "#ffe600", "#ff2828", "#ff00ff", "#ff8c00"};
#define SET(i) settings[i].value
static double defaults[S_COUNT]; /* for Reset to Defaults */

__attribute__((constructor)) static void keep_defaults(void)
{
    for (int i = 0; i < S_COUNT; i++)
        defaults[i] = SET(i);
}

/* The game, for the gameplay options. */
static BYTE *exe;
#define AT(rva, type) (*(type *)(exe + (rva)))
typedef char *(*CmdFn)(char *name, char *val, int x); /* "+cmd" bind: val "1.0" on press, "0" on release */
static CmdFn orig_block, orig_use, orig_jump, orig_lean[3], orig_creep, orig_forward, orig_joyforward, orig_runon;
static void (*setup_input)(void);
static void (*climb_state)(void);                     /* sets G_CLIMBING (and the jump's ground flags) */
static void (*climb_break)(int obj, int push, int x); /* push 0: let go without the jump-off */
static void (*config_set)(const char *name, int type, INT64 value);
static int (*on_ground)(int obj);
static void (*bind_redraw)(void *row);               /* a key binding row: its label and keys anew */
static const char *options_status = "not installed"; /* NULL once the gameplay options are active */
static int commands_set_up;    /* the engine set up input after the module hooked it */
static int scripts_told;       /* the script variables are set (config is up by the first menu) */
static BYTE mod_cmds[3][0x98]; /* the module's command table: +mousefix_zoom, +mousefix_detach, the end */
static volatile int zoom_key, jump_key;
static float bow_pull = -1;   /* the draw bow_zoom was last given (0 to 1), -1 with no bow attack */
static int run_held;          /* +runon is held (Speed Tiers) */
static int walk_held;         /* +runon is held as the Walk key (Speed Tiers: Run by Default) */
static int creep_on;          /* the creep key is held, or Creep Toggle holds it */
static double forward_key;    /* the forward key's last value: 4 (+walkfast), 0 let go */
static double joy_forward;    /* the stick's last +joyforward value */
static int regrab_obj;        /* Safe Detach: this object grabs no rope or ladder before regrab_until */
static LONGLONG regrab_until;

static struct MouseStats {  /* this second's counts for the log's "mouse" line, under lock */
    LONGLONG since;         /* QPC time the second started */
    unsigned frames, packets, rescued;
    unsigned bow, sword, slowed; /* turn frames with the bow drawn, sword swing or block, other slowdown */
    double raw[2];          /* raw input packets, as SDL's input thread read them */
    double polled[2];       /* what SDL_GetRelativeMouseState gave the game */
    double look[2];         /* what the look binding took */
    double gap, unused;     /* counts dropped after a polling gap, and left unused by mouse look */
    double turn[2];         /* turn the game asked for, in angle units before rounding */
} stats;
static FILE *log_file;      /* thief_mousefix.log */
static FILE *dbg;           /* THIEF_MOUSEFIX_DEBUG=<path>: every packet, poll, axis and turn */

void axis_x_tramp(void);
void axis_y_tramp(void);
void turn_tramp(void);
void fov_tramp(void);
void grab_tramp(void);
void capture_tramp(void);
__attribute__((used)) BYTE *grab_resume; /* the grab check, past the 6 bytes grab_tramp runs */
__attribute__((used)) BYTE *capture_bind, *capture_end, *capture_keep; /* where capture_tramp goes on */
__attribute__((used)) int capture_name, capture_mods; /* the key's name from rbp, the modifiers held from r15 */

/* Trampolines are entered by a call from the patch site, so rsp is 8 mod 16 on entry. */
__asm__(
    ".text\n"
    ".globl axis_x_tramp\n"
    "axis_x_tramp:\n"
    "    movl %r14d, %ecx\n" /* stock value, as the game computes it */
    "    sarl $1, %ecx\n"
    "    movswl %di, %eax\n"
    "    subl %ecx, %eax\n"
    "    movl %eax, %ecx\n"
    "    xorl %edx, %edx\n"
    "    subq $40, %rsp\n"
    "    call axis_value\n" /* float in xmm0, like the replaced cvtdq2ps */
    "    addq $40, %rsp\n"
    "    ret\n"
    ".globl axis_y_tramp\n"
    "axis_y_tramp:\n"
    "    movl %r12d, %ecx\n"
    "    sarl $1, %ecx\n"
    "    movswl %r15w, %eax\n"
    "    subl %ecx, %eax\n"
    "    movl %eax, %ecx\n"
    "    movl $1, %edx\n"
    "    subq $40, %rsp\n"
    "    call axis_value\n"
    "    addq $40, %rsp\n"
    "    ret\n"
    ".globl turn_tramp\n"
    "turn_tramp:\n" /* keeps every register but si, bx, ax as the game left them */
    "    pushq %rcx\n"
    "    pushq %rdx\n"
    "    pushq %r8\n"
    "    pushq %r9\n"
    "    pushq %r10\n"
    "    pushq %r11\n"
    "    subq $0x88, %rsp\n"
    "    movups %xmm0, 0x28(%rsp)\n"
    "    movups %xmm1, 0x38(%rsp)\n"
    "    movups %xmm2, 0x48(%rsp)\n"
    "    movups %xmm3, 0x58(%rsp)\n"
    "    movups %xmm4, 0x68(%rsp)\n"
    "    movups %xmm5, 0x78(%rsp)\n"
    "    movaps %xmm3, %xmm0\n"
    "    movaps %xmm2, %xmm1\n"
    "    leaq 0x20(%rsp), %r8\n"
    "    call turn_units\n"
    "    movl 0x20(%rsp), %eax\n"
    "    addw %ax, %si\n"
    "    movl 0x24(%rsp), %eax\n"
    "    subw %ax, %bx\n"
    "    movups 0x28(%rsp), %xmm0\n"
    "    movups 0x38(%rsp), %xmm1\n"
    "    movups 0x48(%rsp), %xmm2\n"
    "    movups 0x58(%rsp), %xmm3\n"
    "    movups 0x68(%rsp), %xmm4\n"
    "    movups 0x78(%rsp), %xmm5\n"
    "    addq $0x88, %rsp\n"
    "    popq %r11\n"
    "    popq %r10\n"
    "    popq %r9\n"
    "    popq %r8\n"
    "    popq %rdx\n"
    "    popq %rcx\n"
    "    ret\n"
    ".globl fov_tramp\n"
    "fov_tramp:\n"
    "    movsd fov_zoom_scale(%rip), %xmm2\n"
    "    ret\n"
    /* Jumped to from the climb grab check's first 6 bytes (mov rax, rsp; mov [rax+8], ecx), so the stack
       is as at its entry. Returns 0 ("no grab") for the object Safe Detach let go, else runs those two
       instructions and goes on in the game's function. */
    ".globl grab_tramp\n"
    "grab_tramp:\n"
    "    pushq %rcx\n"
    "    pushq %rdx\n"
    "    pushq %r8\n"
    "    pushq %r9\n"
    "    subq $0x68, %rsp\n"
    "    movups %xmm0, 0x20(%rsp)\n"
    "    movups %xmm1, 0x30(%rsp)\n"
    "    movups %xmm2, 0x40(%rsp)\n"
    "    movups %xmm3, 0x50(%rsp)\n"
    "    call grab_blocked\n"
    "    movups 0x20(%rsp), %xmm0\n"
    "    movups 0x30(%rsp), %xmm1\n"
    "    movups 0x40(%rsp), %xmm2\n"
    "    movups 0x50(%rsp), %xmm3\n"
    "    addq $0x68, %rsp\n"
    "    popq %r9\n"
    "    popq %r8\n"
    "    popq %rdx\n"
    "    popq %rcx\n"
    "    testl %eax, %eax\n"
    "    jz 1f\n"
    "    xorl %eax, %eax\n"
    "    ret\n"
    "1:  movq %rsp, %rax\n"
    "    movl %ecx, 8(%rax)\n"
    "    jmp *grab_resume(%rip)\n"
    /* Jumped to from the binder's key capture in place of: call rax (the menu's filter for the key); test
       eax, eax; je end. The stack is as in the capture function's body. A key the filter takes goes to
       capture_key, which can have the capture ignore it and wait on. */
    ".globl capture_tramp\n"
    "capture_tramp:\n"
    "    call *%rax\n"
    "    testl %eax, %eax\n"
    "    jz 1f\n"
    "    movslq capture_name(%rip), %rcx\n"
    "    addq %rbp, %rcx\n"
    "    movslq capture_mods(%rip), %rdx\n"
    "    addq %r15, %rdx\n"
    "    call capture_key\n"
    "    testl %eax, %eax\n"
    "    jz 2f\n"
    "    jmp *capture_keep(%rip)\n"
    "1:  jmp *capture_end(%rip)\n"
    "2:  jmp *capture_bind(%rip)\n");

static LONGLONG now_ticks(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart;
}

/* printf at buf + n (buf has size bytes, n of them used); returns the new n, at most size - 1, so a
   cut text stays terminated and a next call cannot write past the end. */
__attribute__((format(printf, 4, 5))) static int append(char *buf, int size, int n, const char *fmt, ...)
{
    va_list ap;
    int w;

    if (n < 0 || n >= size - 1)
        return size - 1;
    va_start(ap, fmt);
    w = vsnprintf(buf + n, size - n, fmt, ap);
    va_end(ap);
    buf[size - 1] = 0; /* msvcrt leaves a cut text unterminated */
    return w < 0 || n + w >= size - 1 ? size - 1 : n + w;
}

/* One line of thief_mousefix.log, after the local time. The file is unbuffered, so a crash keeps
   every line before it, and each line is one write, so threads do not mix theirs. */
__attribute__((format(printf, 1, 2))) static void log_line(const char *fmt, ...)
{
    char line[1024];
    SYSTEMTIME t;
    va_list ap;
    int n;

    if (!log_file)
        return;
    GetLocalTime(&t);
    n = snprintf(line, sizeof line, "%02u:%02u:%02u.%03u ", (unsigned)t.wHour, (unsigned)t.wMinute,
                 (unsigned)t.wSecond, (unsigned)t.wMilliseconds);
    va_start(ap, fmt);
    vsnprintf(line + n, sizeof line - n, fmt, ap);
    va_end(ap);
    line[sizeof line - 2] = '\n', line[sizeof line - 1] = 0; /* msvcrt leaves a cut line unterminated */
    fputs(line, log_file);
}

/* A path for the log: UTF-8, with the user profile folder as %USERPROFILE% to keep user names out. */
static const char *log_path(const WCHAR *path, char *out, int size)
{
    WCHAR profile[MAX_PATH];
    DWORD n = GetEnvironmentVariableW(L"USERPROFILE", profile, MAX_PATH);
    int used = 0;

    if (n && n < MAX_PATH && !_wcsnicmp(path, profile, n) && (path[n] == L'\\' || !path[n])) {
        used = sprintf(out, "%%USERPROFILE%%");
        path += n;
    }
    if (!WideCharToMultiByte(CP_UTF8, 0, path, -1, out + used, size - used, NULL, NULL))
        out[used] = 0;
    return out;
}

/* Modules from outside the Windows folder: the game's own, and overlays or hooks that could get in
   the way of input (Steam, Discord, RivaTuner, ReShade...). */
static void log_modules(void)
{
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    MODULEENTRY32W m = {.dwSize = sizeof m};
    WCHAR windir[MAX_PATH];
    UINT n = GetWindowsDirectoryW(windir, MAX_PATH);
    char text[3 * MAX_PATH];

    if (snap == INVALID_HANDLE_VALUE)
        return;
    for (BOOL ok = Module32FirstW(snap, &m); ok; ok = Module32NextW(snap, &m))
        if (!n || n >= MAX_PATH || _wcsnicmp(m.szExePath, windir, n))
            log_line("module %s\n", log_path(m.szExePath, text, sizeof text));
    CloseHandle(snap);
}

/* A second of mouse input: raw packets in, what the game polled and handed to mouse look, what got
   dropped, and the turn that came out, as degrees per count (Mouse Sensitivity x 0.022 if exact). */
static void log_mouse(const struct MouseStats *s, LONGLONG t)
{
    static int modules_logged;
    double deg[2] = {s->turn[0] * 360.0 / 65536.0, s->turn[1] * 360.0 / 65536.0};
    char ratio[2][24] = {"-", "-"};

    for (int i = 0; i < 2; i++)
        if (s->look[i] != 0)
            snprintf(ratio[i], sizeof ratio[i], "%.6f", fabs(deg[i] / s->look[i]));
    log_line("mouse %.2fs %u frames: raw %u packets (%u rescued) x %+g y %+g, polled x %+g y %+g, "
             "look x %+g y %+g, dropped %g after a pause %g unused, turned yaw %+.3f pitch %+.3f deg, "
             "deg/count yaw %s pitch %s, slowed frames: bow drawn %u, sword %u%s, other %u\n",
             (double)(t - s->since) / (double)idle_ticks, s->frames, s->packets, s->rescued, s->raw[0],
             s->raw[1], s->polled[0], s->polled[1], s->look[0], s->look[1], s->gap, s->unused, deg[0],
             deg[1], ratio[0], ratio[1], s->bow, s->sword, SET(S_SWORD_SLOWDOWN) ? "" : " (undone)", s->slowed);
    if (!modules_logged) {
        modules_logged = 1;
        log_modules();
    }
}

/* NEXTRAWINPUTBLOCK for 64-bit (mingw's macro needs QWORD, which its headers do not define). */
static RAWINPUT *next_block(RAWINPUT *r)
{
    return (RAWINPUT *)(((ULONG_PTR)r + r->header.dwSize + 7) & ~(ULONG_PTR)7);
}

/* SDL3's raw input thread calls this through its import table. */
static UINT WINAPI hook_get_raw_input_buffer(PRAWINPUT data, PUINT size, UINT header_size)
{
    UINT cap = data && size ? *size : 0, n, got = 0;
    BYTE *p = (BYTE *)data, *end = p + cap;

    if (cap)
        memset(data, 0, cap); /* so a failed call shows what it wrote */
    n = real_get_raw_input_buffer(data, size, header_size);
    if (n == (UINT)-1 && cap && GetLastError() == ERROR_INSUFFICIENT_BUFFER) {
        /* With room for exactly one packet the call dequeues it into the buffer, yet fails. */
        while (p + sizeof(RAWINPUTHEADER) <= end && ((RAWINPUT *)p)->header.dwSize &&
               ((RAWINPUT *)p)->header.dwSize <= (UINT)(end - p)) {
            got++;
            p = (BYTE *)next_block((RAWINPUT *)p);
        }
        if (got)
            n = got;
    }
    if (n && n != (UINT)-1) {
        long sum[2] = {0, 0};
        unsigned mice = 0;
        RAWINPUT *r = data;
        for (UINT i = 0; i < n; i++, r = next_block(r))
            if (r->header.dwType == RIM_TYPEMOUSE && !(r->data.mouse.usFlags & MOUSE_MOVE_ABSOLUTE)) {
                sum[0] += r->data.mouse.lLastX;
                sum[1] += r->data.mouse.lLastY;
                mice++;
            }
        AcquireSRWLockExclusive(&lock);
        stats.packets += mice;
        stats.rescued += got;
        stats.raw[0] += sum[0];
        stats.raw[1] += sum[1];
        ReleaseSRWLockExclusive(&lock);
        if (dbg)
            fprintf(dbg, "R %lld %u %ld %ld %u\n", now_ticks(), n, sum[0], sum[1], got);
    }
    return n;
}

/* ---- Gameplay options ---- */

/* Strings for the calls the module makes to command handlers (they read the value, use_weapon also
   the name, which it shares with use_item). */
static char cmd_down[] = "1.0", cmd_up[] = "0", name_block[] = "block", name_use[] = "use_weapon",
            name_jump[] = "jump", name_creep[] = "creepon", name_forward[] = "forward", cmd_fast[] = "4";
static int block_latched;   /* Block Toggle passed a press on and keeps its release */
static int aim_latched;     /* Bow Aim Toggle passed a press (the draw) on and keeps its release */
static int lean_held = -1;  /* the lean Lean Toggle holds: 0 left, 1 right, 2 forward */
static int keep_block, keep_use, keep_lean[3], keep_creep; /* releases the module keeps from the game */
static int use_down;        /* the attack button is held (its press reached the game) */

static void format_settings(void);
static int keys_unsaved; /* S_KEYS_SET is 1, but thief_mousefix.cfg gets 0 until the game quits */
static volatile LONGLONG save_due; /* QPC time to write thief_mousefix.cfg (a setting changed), 0 if none */

static int pressed(const char *val)
{
    return val && atof(val) != 0;
}

/* The Bow service, if its vtable is the one checked at install; calls its vtable [slot]. */
static void **bow_service(void)
{
    void **s = AT(G_BOW_SERVICE, void **);
    return s && *s == exe + bow_vtbl_rva ? s : NULL;
}

static int bow_call(void **s, int slot)
{
    return ((int (*)(void *))((void **)*s)[slot])(s);
}

static int bow_out(void)
{
    void **s = bow_service();
    return s && bow_call(s, 7);
}

static void release_block(void)
{
    block_latched = 0;
    orig_block(name_block, cmd_up, 0);
}

static char *hook_block(char *name, char *val, int x)
{
    void **bow;

    if (!pressed(val)) {
        if (keep_block) {
            keep_block = 0;
            return NULL;
        }
        return orig_block(name, val, x);
    }
    keep_block = 0;
    if (SET(S_BLOCK_CANCELS_BOW) && AT(G_BOW_ATTACK, int) && (bow = bow_service()) && bow_call(bow, 7)) {
        int r = bow_call(bow, 10); /* AbortAttack: no shot, the arrow goes back to the quiver */
        log_line("block cancelled the bow attack (%d)\n", r);
        keep_block = 1; /* the game never sees this press: nothing queued for the sword */
        if (aim_latched || use_down) {
            aim_latched = 0;
            orig_use(name_use, cmd_up, 0); /* the draw is over: its release now, before any new draw */
            keep_use = use_down;           /* held (no toggle): its own release would come later */
        }
        return NULL;
    }
    if (SET(S_BLOCK_TOGGLE) && AT(G_SWORD_OUT, int)) {
        keep_block = 1;
        if (block_latched || AT(G_BLOCKING, int) || AT(G_BLOCK_QUEUED, int)) {
            release_block();
            return NULL;
        }
        block_latched = 1;
    }
    return orig_block(name, val, x);
}

static char *hook_use(char *name, char *val, int x)
{
    if (!pressed(val)) {
        use_down = 0;
        if (keep_use) {
            keep_use = 0;
            return NULL;
        }
        return orig_use(name, val, x);
    }
    keep_use = 0;
    use_down = 1;
    if (block_latched && AT(G_SWORD_OUT, int))
        release_block(); /* an attack ends a toggled block */
    if (SET(S_BOW_AIM_TOGGLE) && bow_out()) {
        keep_use = 1;
        if (aim_latched) {
            aim_latched = 0;
            if (AT(G_BOW_ATTACK, int))
                return orig_use(name, cmd_up, x); /* the second click shoots */
            orig_use(name, cmd_up, x); /* the draw ended on its own (11 s, weapon switch): release, draw anew */
        }
        aim_latched = 1;
    }
    return orig_use(name, val, x);
}

/* Lean Toggle: a press leans until the next press of that key; from another lean the game leans the
   new way at once. The game ends a lean by itself too (it needs the player standing on the ground). */
static char *lean(int i, char *name, char *val, int x)
{
    BYTE *mode = AT(G_PLAYER_MODE, BYTE *);
    char *r;

    if (!pressed(val)) {
        if (keep_lean[i]) {
            keep_lean[i] = 0;
            return NULL;
        }
        return orig_lean[i](name, val, x);
    }
    keep_lean[i] = 0;
    if (!SET(S_LEAN_TOGGLE))
        return orig_lean[i](name, val, x);
    keep_lean[i] = 1;
    if (lean_held >= 0 && !(mode && mode[MODE_LEANING]))
        lean_held = -1;
    if (lean_held == i) {
        lean_held = -1;
        return orig_lean[i](name, cmd_up, x);
    }
    r = orig_lean[i](name, val, x);
    lean_held = mode && mode[MODE_LEANING] ? i : -1;
    return r;
}
static void release_lean(void)
{
    static char name[] = "leanleft"; /* the handlers do not read it */
    const BYTE *mode = AT(G_PLAYER_MODE, BYTE *);
    int i = lean_held;

    lean_held = -1;
    if (mode && mode[MODE_LEANING]) /* else the game has ended it */
        orig_lean[i](name, cmd_up, 0);
}
static char *hook_lean_left(char *name, char *val, int x) { return lean(0, name, val, x); }
static char *hook_lean_right(char *name, char *val, int x) { return lean(1, name, val, x); }
static char *hook_lean_forward(char *name, char *val, int x) { return lean(2, name, val, x); }

static void retier(void);

/* Whether the player creeps by the creep key (held or toggled), not by the Walk key. */
static int creeping(void)
{
    return creep_on && AT(G_CREEP_HELD, int);
}

/* A save or a mission loaded: the game has made the player's mode anew, at no speed, but its creep flag
   and what the module remembers of the keys are left from before, so the first creep press would end a
   creep that is not there. As if every key the module follows were let go. Told by hook_make_mode (the
   new mode can be at the old one's address) or, failing that, by the mode's new address. */
static void new_player(void)
{
    if (creep_on || walk_held)
        orig_creep(name_creep, cmd_up, 0);
    creep_on = walk_held = run_held = use_down = 0;
    keep_block = keep_use = keep_creep = keep_lean[0] = keep_lean[1] = keep_lean[2] = 0;
    zoom_key = jump_key = 0;
    lean_held = -1; /* the new mode does not lean */
    forward_key = joy_forward = 0;
}

static void (*make_mode)(void);  /* the game's: makes the player's mode (G_PLAYER_MODE) */
static volatile LONG modes_made; /* how many times it has, since the module started */

/* Stands in for the two calls that make the player's mode: a load, a new mission. */
__attribute__((used)) void hook_make_mode(void)
{
    make_mode();
    InterlockedIncrement(&modes_made);
}

/* Creep on or off. The Walk key is the game's creep too (it halves the run), and creeping then has the
   forward key walk, for half of that. */
static char *set_creep(int on, int x)
{
    char *r;
    creep_on = on;
    r = orig_creep(name_creep, on || walk_held ? cmd_down : cmd_up, x);
    if (SET(S_SPEED_TIERS) == 2)
        retier();
    return r;
}

static char *hook_creep(char *name, char *val, int x)
{
    (void)name;
    if (!pressed(val)) {
        if (keep_creep) {
            keep_creep = 0;
            return NULL;
        }
        return set_creep(0, x);
    }
    keep_creep = 0;
    if (SET(S_CREEP_TOGGLE) && AT(G_PLAYER_MODE, BYTE *)) {
        keep_creep = 1;
        if (creeping())
            return set_creep(0, x);
    }
    return set_creep(1, x);
}

static char *hook_jump(char *name, char *val, int x)
{
    jump_key = pressed(val);
    return orig_jump(name, val, x);
}

static char *zoom_command(char *name, char *val, int x)
{
    (void)name, (void)x;
    zoom_key = pressed(val);
    return NULL;
}

/* Speed Tiers, Walk by Default (Thief 2): the forward key (+walkfast, forward 4, 11) walks (forward 2,
   5.5), which also sets the game's walk flag, so +runon doubles it and +creepon halves it.
   Run by Default: the forward key runs, +runon is the Walk key (see set_creep), and creeping makes
   forward 4 a 2, so the creep key still gives 2.75. */
static char *hook_forward(char *name, char *val, int x)
{
    static char walk[] = "2";
    int tiers = (int)SET(S_SPEED_TIERS);
    forward_key = val ? atof(val) : 0;
    return orig_forward(name, forward_key == 4 && (tiers == 1 || (tiers == 2 && creeping())) ? walk : val, x);
}

/* The stick gives speed -2 x its value (forward is < 0) and no walk flag, so neither the walk tier nor
   Run reach it: Walk by Default halves its forward instead, unless Run is held, and Run by Default
   halves it while creeping (the game halves it once more). */
static char *hook_joyforward(char *name, char *val, int x)
{
    static char half[32];
    int tiers = (int)SET(S_SPEED_TIERS);
    joy_forward = val ? atof(val) : 0;
    if (!(joy_forward < 0) || !(tiers == 1 ? !run_held : tiers == 2 && creeping()))
        return orig_joyforward(name, val, x);
    snprintf(half, sizeof half, "%g", joy_forward / 2);
    return orig_joyforward(name, half, x);
}

/* The tier changed: a held forward key (Run by Default; else the game does it) and the stick get their
   new speed at once, not at the next press or move. */
static void retier(void)
{
    static char joy[] = "joyforward", last[32];
    if (SET(S_SPEED_TIERS) == 2 && forward_key == 4)
        hook_forward(name_forward, cmd_fast, 0);
    if (SET(S_SPEED_TIERS) && joy_forward < 0) {
        snprintf(last, sizeof last, "%g", joy_forward);
        hook_joyforward(joy, last, 0);
    }
}

/* The Run / Walk key. The game has whichever of creep and run came first win while both are held: with
   Walk by Default, Run wins (the creep is let go and pressed again behind it). */
static char *hook_runon(char *name, char *val, int x)
{
    int down = pressed(val), over;
    char *r;
    run_held = down;
    if (down && SET(S_SPEED_TIERS) == 2) {
        walk_held = 1;
        return set_creep(creep_on, x);
    }
    if (walk_held) {
        walk_held = 0;
        return set_creep(creep_on, x);
    }
    over = down && SET(S_SPEED_TIERS) == 1 && creeping();
    if (over)
        orig_creep(name_creep, cmd_up, x);
    r = orig_runon(name, val, x);
    if (over)
        orig_creep(name_creep, cmd_down, x);
    retier();
    return r;
}

/* Safe Detach: as crouch with crouch_unmount set (the game's crouch command does the same calls), and no
   grab for REGRAB_MS, so falling along the rope or ladder does not catch it again at once. */
static char *detach_command(char *name, char *val, int x)
{
    BYTE *mode = AT(G_PLAYER_MODE, BYTE *);
    int player = AT(G_PLAYER, int);

    (void)name, (void)x;
    if (!pressed(val) || !player || (mode && *(int *)(mode + 0x24) == 7) || AT(G_INPUT_LOCK, int))
        return NULL; /* mode 7 and the lock: input off, as the game's movement commands check */
    climb_state();
    if (!AT(G_CLIMBING, int))
        return NULL;
    regrab_obj = player;
    regrab_until = now_ticks() + idle_ticks * REGRAB_MS / 1000;
    climb_break(player, 0, 0);
    log_line("safe detach from a rope or ladder\n");
    return NULL;
}

/* From grab_tramp: whether the climb grab check is to find nothing for obj. */
__attribute__((used)) int grab_blocked(int obj)
{
    return obj && obj == regrab_obj && now_ticks() < regrab_until;
}

/* ---- Key bindings ---- */

/* The input binder, if its vtable is the one checked at install. Slots used: [12] runs a command line and
   returns its text, [22] registers a command table, [27] and [28] set and get the context (1: in game),
   [31] gives the first key a command is bound to. */
static void **find_binder(void)
{
    void **binder = AT(G_BINDER, void **);
    return binder && *binder == exe + sig_rva[SIG_BINDER_VTBL] ? binder : NULL;
}

__attribute__((format(printf, 2, 3))) static const char *binder_run(void **binder, const char *fmt, ...)
{
    char line[256];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(line, sizeof line, fmt, ap);
    va_end(ap);
    line[sizeof line - 1] = 0;
    return ((const char *(*)(void *, const char *))((void **)*binder)[12])(binder, line);
}

/* The command a key (as "k+ctrl") is bound to in the current context, or NULL. */
static const char *key_command(void **binder, const char *key)
{
    const char *cmd = binder_run(binder, "bind %s", key);
    return cmd && *cmd ? cmd : NULL;
}

static const struct {
    const char *key, *cmd;
} default_keys[] = {{"f", "+runon"}, {"g", "+mousefix_detach"}, {"t", "+mousefix_zoom"}};

/* Default keys of the module's commands, free in the game's own bindings. They are what Reset Bind and
   Reset All Binds give, and the first time the module runs (S_KEYS_SET) it binds each one whose command has no
   key and whose key does nothing. The game writes user.bnd, with the keys, when it quits or the options
   close, so that it ran is saved only at the game's quit (hook_sdl_quit, keys_unsaved): after a crash the
   next start binds them again (where still free), not never. */
static void set_default_keys(void **binder)
{
    void **vtbl = *binder;
    int context = 1;

    ((void (*)(void *, int *))vtbl[28])(binder, &context);
    ((void (*)(void *, int, int))vtbl[27])(binder, 1, 1);
    for (size_t i = 0; i < sizeof default_keys / sizeof *default_keys; i++) {
        const char *key = default_keys[i].key, *cmd = default_keys[i].cmd, *used;
        char has[64] = "";
        binder_run(binder, "binddef %s %s", key, cmd);
        if (SET(S_KEYS_SET))
            continue;
        ((void (*)(void *, const char *, char *, int))vtbl[31])(binder, cmd, has, sizeof has);
        used = key_command(binder, key);
        if (!has[0] && !used)
            binder_run(binder, "bind %s %s", key, cmd);
        log_line("default key %s for %s: %s%s\n", key, cmd, has[0] ? "has a key, " : used ? "taken by " : "bound",
                 has[0] ? has : used ? used : "");
    }
    ((void (*)(void *, int, int))vtbl[27])(binder, context, 1);
    if (!SET(S_KEYS_SET))
        SET(S_KEYS_SET) = keys_unsaved = 1; /* saved as 0 until the quit (format_settings) */
}

static char *binds_page; /* the Keyboard Bindings page as served, for its rows' labels */

/* The label of the Keyboard Bindings row for cmd, less what is in brackets; cmd itself if none. The
   module's own rows are not on the page without the dxgi.dll start, but user.bnd can have their keys. */
static void action_label(const char *cmd, char *out, size_t size)
{
    const char *const texts[] = {binds_page ? binds_page : "", ZOOM_BIND};
    char find[160];
    const char *at, *tag, *end;

    snprintf(find, sizeof find, "command=\"%s\"", cmd);
    find[sizeof find - 1] = 0;
    for (int i = 0; i < 2; i++) {
        if (!(at = strstr(texts[i], find)))
            continue;
        for (tag = at; tag > texts[i] && *tag != '<'; tag--)
            ;
        if ((tag = strstr(tag, "label=\"")) && tag < at) {
            tag += 7;
            end = tag + strcspn(tag, "\"(");
            while (end > tag && end[-1] == ' ')
                end--;
            snprintf(out, size, "%.*s", (int)(end - tag), tag);
            return;
        }
    }
    snprintf(out, size, "%s", cmd);
}

#define ROW_COMMAND sig_rva[SIG_ROW_COMMAND] /* std::string: a key binding row's command */
#define ROW_LABEL sig_rva[SIG_ROW_LABEL]     /* std::string: its label, $name for a translated one */
#define ROW_FILTER sig_rva[SIG_ROW_FILTER]   /* int: the keys it takes; 2: keyboard and mouse */

static int bare_modifier(const char *key)
{
    return !strcmp(key, "ctrl") || !strcmp(key, "alt") || !strcmp(key, "shift");
}

/* From capture_tramp: whether the capture is to ignore key and wait on. The game gives a key to the new
   action and silently takes it from the old one: here a key another action uses shows that action in
   the row, and only a second press takes it. Another key or Escape works as usual. */
__attribute__((used)) int capture_key(const char *key, unsigned *modifiers)
{
    static char asked[128], let_go[128]; /* the key asked about; and its modifiers not let go yet */
    static double asked_in; /* the capture that was in, by its start time */
    static LONGLONG asked_at;
    BYTE *row = AT(G_BIND_ROW, BYTE *);
    void **binder = find_binder();
    const MsvcString *s;
    MsvcString label, *row_label;
    const char *cmd, *used;
    char who[96], text[160], held[16], *mod;
    int again;

    if (!row || !binder || *(int *)(row + ROW_FILTER) != 2)
        return 0;
    if (asked_in != AT(G_BIND_STARTED, double))
        asked[0] = let_go[0] = 0;
    snprintf(held, sizeof held, "+%.8s", key);
    mod = bare_modifier(key) ? strstr(let_go, held) : NULL;
    if (!key[0] || mod) {
        if (mod)
            *mod = ' '; /* the modifier of the key asked about, let go: pressed anew, it is a key */
        *modifiers = 0;
        return 1;
    }
    s = (const MsvcString *)(row + ROW_COMMAND);
    cmd = s->cap > 15 ? s->u.ptr : s->u.buf;
    if (!(used = key_command(binder, key)) || !strcmp(used, cmd))
        return 0;
    again = !strcmp(asked, key);
    if (again && now_ticks() - asked_at >= idle_ticks * CONFIRM_MS / 1000) {
        log_line("key %s: from %s to %s\n", key, used, cmd);
        return 0;
    }
    if (bare_modifier(key))
        *modifiers = 0;
    snprintf(let_go, sizeof let_go, "%s", key);
    if (again)
        return 1;
    snprintf(asked, sizeof asked, "%s", key);
    asked_in = AT(G_BIND_STARTED, double);
    asked_at = now_ticks();
    action_label(used, who, sizeof who);
    snprintf(text, sizeof text, "%s uses this key: press it again to replace", who);
    /* The row draws itself anew from its label; the capture's end draws all rows with their own. */
    row_label = (MsvcString *)(row + ROW_LABEL);
    label = *row_label;
    *row_label = (MsvcString){.u.ptr = text, .size = strlen(text), .cap = sizeof text};
    bind_redraw(row);
    *row_label = label;
    return 1;
}

/* Replaces the engine's call that sets up input (command tables, then user.bnd): registers the
   module's command first. The engine copies the command tables here, hooked ones included. */
__attribute__((used)) void hook_setup_input(void)
{
    void **binder = find_binder();

    commands_set_up = 1;
    if (binder)
        ((void (*)(void *, void *))((void **)*binder)[22])(binder, mod_cmds);
    else
        log_line("input binder not found: no +mousefix_zoom and +mousefix_detach commands\n");
    setup_input();
    if (binder)
        set_default_keys(binder);
}

/* Replaces the bow zoom update, which a bow attack calls each frame (active: drawing or held; pull:
   how far) and the bow code until the zoom has worn off. Stock: with Options > Game > Bow Zoom on,
   3 s fully drawn start a zoom of 1.5 per second up to 3; otherwise it falls 3.5 per second. */
__attribute__((used)) void bow_zoom(int active, float pull)
{
    static int zooming;
    static float from, since;
    static unsigned out_ms; /* G_NOW_MS when the zoom-out began: the game's float copy loses ms after 4.6 h */
    float *cam = AT(G_CAMERA, float *), *zoom = &AT(G_BOW_ZOOM, float), t = AT(G_ARM_TIME, float), z;
    float *out_start = &AT(G_ZOOM_OUT_START, float), *out_from = &AT(G_ZOOM_OUT_FROM, float);
    int drawn = active && *head_speed == BOW_PULL_SPEED; /* the 'bowpull' hold: t counts it */

    bow_pull = active ? pull : -1; /* pull: min(1, arm time / full draw time), 0x1404556ef */
    if (!cam)
        return;
    if (drawn && ((AT(G_BOW_ZOOM_ON, int) && t > SET(S_ZOOM_DELAY)) || zoom_key)) {
        if (!zooming || t < since) { /* t < since: a zoom cut off by a load or weapon switch */
            zooming = 1;
            from = *zoom > 1 ? *zoom : 1;
            since = t;
        }
        *out_start = 0; /* the next zoom-out starts from wherever this one ends */
        z = from + (t - since) * 1.5f;
        if (z > SET(S_ZOOM_MAX))
            z = (float)SET(S_ZOOM_MAX);
        if (z < 1)
            z = 1;
        *zoom = cam[1] = z;
        return;
    }
    zooming = 0;
    z = *zoom;
    if (z > 1) {
        unsigned now = AT(G_NOW_MS, unsigned);
        if (*out_start == 0)
            *out_start = (float)(now | 1), *out_from = z, out_ms = now; /* nonzero: the game's "zooming out" */
        else
            *zoom = z = *out_from - (float)(now - out_ms) * 0.0035f;
        if ((double)z < 1.04) {
            *zoom = cam[1] = 1;
            *out_start = 0;
            return;
        }
    }
    cam[1] = z;
}

/* What the toggles hold now, for the HUD script's Toggle Indicators (mousefix_toggle_state, bits):
   1 creep, 2 lean left, 4 lean right, 8 lean forward, 16 block, 32 bow aim. */
static void tell_toggles(const BYTE *mode)
{
    static int told = -1;
    int lean = lean_held >= 0 && mode && mode[MODE_LEANING] ? lean_held : -1;
    int creep = SET(S_CREEP_TOGGLE) && mode && mode[MODE_SLOW] && !mode[MODE_FAST] && creeping();
    int s = creep | (lean >= 0 ? 2 << lean : 0) | block_latched << 4 | aim_latched << 5;

    if (scripts_told && s != told) {
        config_set("mousefix_toggle_state", 1, s);
        told = s;
    }
}

/* The Bow Draw Indicator's state: mousefix_bow_draw_pct (0 to 100) and mousefix_bow_draw_state: 0 no
   draw, 1 drawing (a release would not shoot yet), 2 a release shoots, 3 fully drawn. */
static void tell_bow(void)
{
    static int told_pct = -1, told_state = -1;
    float pull = AT(G_BOW_ATTACK, int) ? bow_pull : -1; /* bow_zoom is not called once the bow is away */
    int state = pull < 0 ? 0 : pull >= 1 ? 3 : pull > BOW_READY ? 2 : 1;
    int pct = pull < 0 ? 0 : (int)lroundf(pull * 100);

    if (!scripts_told || !SET(S_CH_BOW_DRAW))
        return;
    if (pct != told_pct)
        config_set("mousefix_bow_draw_pct", 1, told_pct = pct);
    if (state != told_state)
        config_set("mousefix_bow_draw_state", 1, told_state = state);
}

/* Each frame, from the mouse poll (menus included). */
static void options_frame(void)
{
    static int airborne;
    static const BYTE *known_mode;
    static LONG known_made;
    BYTE *mode;
    int player;

    if (options_status)
        return;
    if (block_latched && !AT(G_SWORD_OUT, int))
        release_block(); /* the sword went away blocking: no block waits for its return */
    if (aim_latched && !bow_out()) { /* the bow went away drawn (weapon switch, death, load) */
        aim_latched = keep_use = 0;
        if (!use_down)
            orig_use(name_use, cmd_up, 0); /* the release the toggle kept */
    }
    mode = AT(G_PLAYER_MODE, BYTE *);
    player = AT(G_PLAYER, int);
    if (mode && player && (mode != known_mode || modes_made != known_made)) {
        if (known_mode) /* not the first mission of this run */
            log_line("player mode made anew%s: held keys and toggles let go\n",
                     mode == known_mode ? " at the old address" : "");
        known_mode = mode;
        known_made = modes_made;
        new_player();
    }
    tell_toggles(mode);
    tell_bow();
    if (!SET(S_BHOP) || !jump_key || !mode || !player) {
        airborne = 0;
        return;
    }
    if (!on_ground(player)) {
        airborne = 1;
        return;
    }
    if (airborne) {
        airborne = 0;
        orig_jump(name_jump, cmd_down, 1); /* landed with jump held: jump again */
        if (!SET(S_BHOP_MANTLE) && (mode = AT(G_PLAYER_MODE, BYTE *)))
            mode[MODE_JUMP] = 0; /* jump is not held as far as mantling goes */
        if (dbg)
            fprintf(dbg, "J %lld\n", now_ticks());
    }
}

static void save_when_due(LONGLONG t);

/* Replaces the poll's SDL_GetRelativeMouseState call: same result, plus a copy for the binder. */
__attribute__((used)) unsigned int hook_get_relative(float *x, float *y)
{
    float d[2] = {0, 0};
    unsigned int buttons = real_get_relative(&d[0], &d[1]);
    LONGLONG t = now_ticks();
    int fresh, report = 0;
    struct MouseStats second = {0};
    AcquireSRWLockExclusive(&lock);
    if (t - stats.since >= idle_ticks) { /* a second is over: log it if the mouse did anything */
        second = stats;
        report = second.packets || second.polled[0] != 0 || second.polled[1] != 0 || second.gap != 0 ||
                 second.unused != 0;
        memset(&stats, 0, sizeof stats);
        stats.since = t;
    }
    stats.frames++;
    stats.polled[0] += d[0];
    stats.polled[1] += d[1];
    /* After a polling gap (menu, focus loss, loading) SDL returns everything since the last poll in
       one go; the game itself drops that motion, so it is not look input. */
    fresh = t - last_poll <= stale_ticks;
    last_poll = t;
    poll_seq++;
    if (!fresh)
        stats.gap += fabsf(d[0]) + fabsf(d[1]);
    for (int i = 0; fresh && i < 2; i++)
        if (d[i] != 0) {
            /* Leftovers the binder never took (menu motion) must not swallow new look input. */
            if (acc[i] != 0 && t - acc_since[i] > stale_ticks)
                stats.unused += fabsf(acc[i]), acc[i] = 0;
            if (acc[i] == 0)
                acc_since[i] = t;
            acc[i] += d[i];
            last_motion = t;
        }
    ReleaseSRWLockExclusive(&lock);
    if (report)
        log_mouse(&second, t);
    if (dbg && (d[0] != 0 || d[1] != 0 || !fresh))
        fprintf(dbg, "P %lld %lu %g %g %d\n", t, GetCurrentThreadId(), d[0], d[1], fresh);
    options_frame();
    save_when_due(t);
    if (x)
        *x = d[0];
    if (y)
        *y = d[1];
    return buttons;
}

/* Binder value for mouse_axisx (axis 0) or mouse_axisy (axis 1); stock = clamped cursor offset. */
__attribute__((used)) float axis_value(int stock, int axis)
{
    LONGLONG t = now_ticks();
    float v;
    AcquireSRWLockExclusive(&lock);
    /* The binder runs every frame in mouse look, so anything older was collected in a menu. */
    if (t - acc_since[axis] > stale_ticks)
        stats.unused += fabsf(acc[axis]), acc[axis] = 0;
    if (t - last_motion >= idle_ticks) {
        /* With the mouse idle the cursor can only have moved by other means (gamepad cursor). */
        v = (float)stock;
    } else if (latched_seq[axis] == poll_seq) {
        /* The binder can run twice a frame (it does after the pause menu) and mturn/mlook store,
           not add: every pass of a frame must see the same value, as with the stock cursor. */
        v = latched[axis];
    } else {
        v = latched[axis] = acc[axis];
        latched_seq[axis] = poll_seq;
        acc[axis] = 0;
        stats.look[axis] += v;
    }
    ReleaseSRWLockExclusive(&lock);
    if (dbg)
        fprintf(dbg, "A %lld %lu %d %d %g\n", t, GetCurrentThreadId(), axis, stock, v);
    return v;
}

/* yaw/pitch arrive as degrees * -32768 / scale, already divided by 0x6000 / head_speed; the game
   divides by 180 and truncates. With the bow drawn (divided by 4) the turn becomes bow_aim x normal;
   a sword swing or block (divided by 2) turns at normal speed if its slowdown is off. With Bow Zoom Sens
   Scaling the turn is divided by the zoom (it multiplies the focal length): the same mouse motion moves
   the same distance on screen, zoomed or not (0% monitor distance match). */
__attribute__((used)) void turn_units(float yaw, float pitch, int out[2])
{
    int speed = *head_speed, bow = speed == BOW_PULL_SPEED, sword = speed == SWORD_SPEED;
    double k = bow ? 0x6000 / BOW_PULL_SPEED * SET(S_BOW_AIM)
             : sword && !options_status && !SET(S_SWORD_SLOWDOWN) ? 0x6000 / SWORD_SPEED : 1.0;
    const float *cam = options_status ? NULL : AT(G_CAMERA, float *);

    if (SET(S_ZOOM_SENS) && cam && cam[1] > 1)
        k /= cam[1];
    double d[2] = {yaw * k / 180.0, pitch * k / 180.0}, u[2] = {d[0] + carry[0], d[1] + carry[1]};
    for (int i = 0; i < 2; i++) {
        double r = floor(u[i] + 0.5);
        carry[i] = u[i] - r;
        out[i] = (int)r;
    }
    AcquireSRWLockExclusive(&lock);
    stats.turn[0] += d[0];
    stats.turn[1] += d[1];
    stats.bow += bow;
    stats.sword += sword;
    stats.slowed += !bow && !sword && speed != 0x6000;
    ReleaseSRWLockExclusive(&lock);
    if (dbg)
        fprintf(dbg, "T %lld %g %g %d %d %.4f %.4f %d\n", now_ticks(), d[0], d[1], out[0], out[1], carry[0],
                carry[1], speed);
}

static const char *find_text(const char *text, size_t len, const char *find)
{
    size_t n = strlen(find);
    for (size_t i = 0; i + n <= len; i++)
        if (text[i] == find[0] && !memcmp(text + i, find, n))
            return text + i;
    return NULL;
}

/* Serves an opened menu document from text (malloc'd), which Close frees; 0 if it cannot. */
static int serve(MenuFile *f, char *text, size_t len)
{
    int slot = -1;

    AcquireSRWLockExclusive(&menu_lock);
    for (int i = 0; slot < 0 && i < (int)(sizeof edited_files / sizeof *edited_files); i++)
        if (!edited_files[i].file)
            slot = i, edited_files[i].file = f, edited_files[i].text = text;
    ReleaseSRWLockExclusive(&menu_lock);
    if (slot < 0) {
        free(text); /* never expected: that many menu documents open at once */
        return 0;
    }
    f->data = text, f->len = (INT64)len, f->pos = 0;
    return 1;
}

/* Serves an opened menu document from an edited copy if any row of menu_rows, or anything else the
   module adds, is in it; returns the number of rows edited. */
static int edit_menu(MenuFile *f)
{
    struct {
        size_t pos, len;
        const char *text;
    } cut[2 * MENU_ROWS + 5], t;
    size_t n = 0, out_len = (size_t)f->len, len = (size_t)f->len;
    const char *slider, *box, *head = NULL, *at;
    char *out, *o, bow_row[1024], value[16];
    int rows = 0, need_head = 0, w;
#define CUT(p, l, t) (n < sizeof cut / sizeof *cut ? (cut[n].pos = (p), cut[n].len = (l), cut[n++].text = (t), 1) : 0)

    for (size_t r = 0; r < MENU_ROWS; r++)
        if ((slider = find_text(f->data, len, menu_rows[r].slider)) &&
            (box = find_text(f->data, len, menu_rows[r].value_box)) &&
            CUT(slider - f->data, strlen(menu_rows[r].slider), menu_rows[r].new_slider) &&
            CUT(box - f->data, strlen(menu_rows[r].value_box), ""))
            rows++, need_head = 1;
    if ((slider = find_text(f->data, len, BOW_ROW_BEFORE))) {
        snprintf(value, sizeof value, "%g", SET(S_BOW_AIM));
        w = snprintf(bow_row, sizeof bow_row, BOW_ROW, value, settings[S_BOW_AIM].min, settings[S_BOW_AIM].max,
                     value);
        if (w > 0 && (size_t)w < sizeof bow_row && CUT(slider - f->data, 0, bow_row))
            rows++, need_head = 1;
    }
    if (!options_status && (at = find_text(f->data, len, MOD_LINK_BEFORE)) && CUT(at - f->data, 0, MOD_LINK))
        rows++;
    if (!options_status && commands_set_up && (at = find_text(f->data, len, ZOOM_BIND_BEFORE)) &&
        CUT(at - f->data, 0, ZOOM_BIND))
        rows++;
    if ((at = find_text(f->data, len, BINDS_AFTER)) && CUT(at - f->data + strlen(BINDS_AFTER), 0, BINDS_STYLE))
        rows++;
    if (!n || (need_head && (!(head = find_text(f->data, len, "</head>")) || !CUT(head - f->data, 0, menu_head))))
        return 0;
#undef CUT
    for (size_t i = 1; i < n; i++) /* by position; the stock strings do not overlap */
        for (size_t j = i; j > 0 && cut[j - 1].pos > cut[j].pos; j--)
            t = cut[j], cut[j] = cut[j - 1], cut[j - 1] = t;
    for (size_t i = 0; i < n; i++)
        out_len += strlen(cut[i].text) - cut[i].len;
    if (!(out = malloc(out_len + 1)))
        return 0;
    o = out;
    for (size_t i = 0, at = 0; i <= n; i++) {
        size_t end = i < n ? cut[i].pos : len;
        memcpy(o, f->data + at, end - at), o += end - at;
        if (i < n)
            o += strlen(strcpy(o, cut[i].text)), at = end + cut[i].len;
    }
    if (find_text(out, out_len, ZOOM_BIND_BEFORE))
        free(binds_page), binds_page = _strdup(out);
    return serve(f, out, out_len) ? rows : 0;
}

/* A growing text: add() appends printf-style; on failure s becomes NULL. */
typedef struct {
    char *s;
    size_t len, cap;
} Text;

__attribute__((format(printf, 2, 3))) static void add(Text *t, const char *fmt, ...)
{
    va_list ap;
    int n;

    va_start(ap, fmt);
    n = _vscprintf(fmt, ap);
    va_end(ap);
    if (n < 0 || !t->s)
        return;
    if (t->len + n + 1 > t->cap) {
        size_t cap = 2 * (t->len + n + 1);
        char *s = realloc(t->s, cap);
        if (!s) {
            free(t->s);
            t->s = NULL;
            return;
        }
        t->s = s, t->cap = cap;
    }
    va_start(ap, fmt);
    vsnprintf(t->s + t->len, n + 1, fmt, ap);
    va_end(ap);
    t->len += n;
}

/* Rows of the Mod Settings page: a control's id is mf_<key>, and its change goes to the module. */
static void add_check(Text *t, int i, const char *label)
{
    const char *k = settings[i].key;
    add(t,
        "<label for=\"mf_%s\">\n<kex_label>%s</kex_label>\n<kex_checkbox unchecked=\"0\" checked=\"1\" id=\"mf_%s\" "
        "value=\"%d\" onchange=\"mousefix.set(event, element, '%s')\">\n<div class=\"unchecked\"></div>\n"
        "<div class=\"checked\"></div>\n</kex_checkbox>\n</label>\n",
        k, label, k, SET(i) != 0, k);
}

static void add_choice(Text *t, int i, const char *label, const char *const *names)
{
    const char *k = settings[i].key;
    add(t,
        "<label for=\"mf_%s\">\n<kex_label>%s</kex_label>\n<kex_carousel id=\"mf_%s\" value=\"%d\" "
        "onchange=\"mousefix.set(event, element, '%s')\">\n",
        k, label, k, (int)SET(i), k);
    for (int v = 0; v <= (int)settings[i].max; v++)
        add(t, "<option value=\"%d\">%s</option>\n", v, names[v]);
    add(t, "</kex_carousel>\n</label>\n");
}

static void add_slider(Text *t, int i, const char *label, double step)
{
    const char *k = settings[i].key;
    add(t,
        "<label for=\"mf_%s\">\n<kex_label>%s</kex_label>\n" FIELD("mf_%s", "id=\"mf_%s_value\" value=\"%g\"") "\n"
        "<kex_range id=\"mf_%s\" min=\"%g\" max=\"%g\" step=\"%g\" value=\"%g\" "
        "onchange=\"mousefix.set(event, element, '%s')\"></kex_range>\n</label>\n",
        k, label, k, k, SET(i), k, settings[i].min, settings[i].max, step, SET(i), k);
}

/* A page of the module, with the options template like the Keyboard Bindings page; t.s is NULL if out
   of memory. */
static Text page_start(const char *script)
{
    Text t = {malloc(16384), 0, 16384};

    add(&t, "<rml>\n<head>\n<link type=\"text/template\" href=\"tpl_options.rml\" />\n<style>\n"
            "options_tbutton.controls { color: var(--button-active-color); }\n"
            "menu_action.no_binds { display: none; }\n" /* Revert would reset the Controls page */
            "</style>\n%s%s</head>\n"
            "<body template=\"options\" data-model=\"thief_options\">\n",
        menu_head, script);
    return t;
}

static char *mod_page(void)
{
    static const char *const speeds[] = {"Off", "Horizontal", "3D"};
    static const char *const zoom_sens[] = {"Off", "Focal (0% MDH)"};
    static const char *const tiers[] = {"Off", "Walk by Default", "Run by Default"};
    static const char *const loot[] = {"Off", "Found / Total", "Found", "Remaining"};
    static const char *const corners[] = {"Default", "Top Left", "Top Right", "Bottom Left", "Bottom Right"};
    Text t = page_start("");

    if (!commands_set_up)
        add(&t, "<options_header>Some of these need the mod's dxgi.dll (see README)</options_header>\n");
    add(&t, "<options_header>Bow</options_header>\n");
    add_check(&t, S_BOW_AIM_TOGGLE, "Bow Aim Toggle");
    add_check(&t, S_BLOCK_CANCELS_BOW, "Block Cancels Bow");
    add_slider(&t, S_ZOOM_DELAY, "Bow Zoom Delay (s)", 0.25);
    add_slider(&t, S_ZOOM_MAX, "Bow Zoom Maximum", 0.25);
    add_choice(&t, S_ZOOM_SENS, "Bow Zoom Sens Scaling", zoom_sens);
    add(&t, "<options_header>Sword</options_header>\n");
    add_check(&t, S_SWORD_SLOWDOWN, "Turn Slowdown");
    add_check(&t, S_BLOCK_TOGGLE, "Block Toggle");
    add(&t, "<options_header>Movement</options_header>\n");
    add_check(&t, S_LEAN_TOGGLE, "Lean Toggle");
    add_check(&t, S_CREEP_TOGGLE, "Creep Toggle");
    add_check(&t, S_BHOP, "Auto Bunny Hop");
    add_check(&t, S_BHOP_MANTLE, "Mantle While Hopping");
    add_choice(&t, S_SPEED_TIERS, "Thief 2 Speed Tiers", tiers);
    add(&t, "<options_header>HUD</options_header>\n"
            "<options_link onclick=\"kex.push_menu('" CROSSHAIR_PAGE "')\">Crosshair</options_link>\n");
    add_choice(&t, S_SPEED, "Speed", speeds);
    add_check(&t, S_TOGGLE_HUD, "Toggle Indicators");
    add_choice(&t, S_LOOT, "Loot Tracker", loot);
    add_check(&t, S_GHOST, "Ghost / Alert");
    add_choice(&t, S_HUD_POS, "HUD Position", corners);
    add_slider(&t, S_HUD_SCALE, "HUD Scale (%)", 25);
    add(&t, "<options_header>Startup (from the next launch on)</options_header>\n");
    add_check(&t, S_SKIP_LOGOS, "Skip Intro Logos");
    add_check(&t, S_SKIP_INTRO, "Skip Intro Movie");
    add(&t, "<options_header>Reset (keeps the sensitivities and FOV)</options_header>\n"
            "<options_link onclick=\"mousefix.reset(element)\">Reset Mod Settings to Defaults</options_link>\n"
            "</body>\n</rml>\n");
    return t.s;
}

/* The Crosshair page: its settings and a live preview (mousefix.preview, from the values in
   mousefix.cfg, which mousefix.set keeps up to date). */
static char *crosshair_page(void)
{
    static const char *const highlights[] = {"No Change", "Color", "Color + Expand"};
    char script[4096]; /* about 40 bytes a setting */
    int n = append(script, sizeof script, 0, "<script>\nmousefix.colors = {");
    Text t;

    for (int i = 0; i < 8; i++)
        n = append(script, sizeof script, n, "'%s', ", color_rgb[i]);
    n = append(script, sizeof script, n, "}\n");
    for (int i = 0; i < S_COUNT; i++)
        n = append(script, sizeof script, n, "mousefix.cfg.%s = %g\n", settings[i].key, SET(i));
    append(script, sizeof script, n, "</script>\n");
    t = page_start(script);
    add(&t, "<options_header>Crosshair (Remastered Graphics only)</options_header>\n"
            "<div id=\"mf_preview\" style=\"position: relative; height: 300dp; margin: 12dp 24dp;\"></div>\n");
    add_choice(&t, S_CROSSHAIR, "Style", crosshairs);
    add_slider(&t, S_CH_SIZE, "Length", 1);
    add_slider(&t, S_CH_GAP, "Center Gap", 1);
    add_slider(&t, S_CH_THICKNESS, "Thickness (0: 1 Pixel)", 1);
    add_slider(&t, S_CH_DOT, "Dot Size (0: Line Width)", 1);
    add_slider(&t, S_CH_OUTLINE, "Outline", 1);
    add_slider(&t, S_CH_OPACITY, "Opacity (%)", 5);
    add_choice(&t, S_CH_COLOR, "Color", color_names);
    add_choice(&t, S_CH_HL, "On What Can Be Used", highlights);
    add_choice(&t, S_CH_HL_COLOR, "Highlight Color", color_names);
    /* One line: a longer header wraps over its rule (seen live). The colors are in the README. */
    add(&t, "<options_header>Bow (a bar under the crosshair, not in the preview)</options_header>\n");
    add_check(&t, S_CH_BOW_DRAW, "Bow Draw Indicator");
    add(&t, "</body>\n</rml>\n");
    return t.s;
}

/* The module's pages, each served in place of a stock page of the same length in the same folder, so
   the game's own Close can release it. */
static const struct {
    const char *name, *from, *title;
    char *(*build)(void);
} pages[] = {
    {MOD_PAGE, MOD_PAGE_FROM, "Mod Settings", mod_page},
    {CROSSHAIR_PAGE, CROSSHAIR_PAGE_FROM, "Crosshair", crosshair_page},
};
_Static_assert(sizeof MOD_PAGE == sizeof MOD_PAGE_FROM && sizeof MOD_PAGE > 16, "same length, not inline");
_Static_assert(sizeof CROSSHAIR_PAGE == sizeof CROSSHAIR_PAGE_FROM && sizeof CROSSHAIR_PAGE > 16,
               "same length, not inline");

/* The game asked for page i (p, n bytes): open its stock page and serve the module's instead. */
static MenuFile *open_page(void *self, int i, const char *p, size_t n)
{
    char stock[MAX_PATH];
    MsvcString s = {.size = n, .cap = n};
    size_t len = strlen(pages[i].name);
    MenuFile *f;
    char *page;

    if (n >= sizeof stock)
        return NULL;
    memcpy(stock, p, n - len);
    strcpy(stock + n - len, pages[i].from);
    s.u.ptr = stock;
    if (!(f = real_rml_open(self, &s)))
        return NULL;
    if (!(page = pages[i].build())) {
        log_line("menu %s: out of memory, showing %s\n", p, pages[i].from);
        return f;
    }
    if (!serve(f, page, strlen(page))) {
        log_line("menu %s: too many menu documents open, showing %s\n", p, pages[i].from);
        return f;
    }
    log_line("menu %s: %s\n", p, pages[i].title);
    return f;
}

static int find_setting(const char *key)
{
    for (int i = 0; i < S_COUNT; i++)
        if (!strcmp(settings[i].key, key))
            return i;
    return -1;
}

/* In range, and whole unless a slider with fractional steps sets it (choices and checks are indexes). */
static int valid_setting(int i, double v)
{
    return v >= settings[i].min && v <= settings[i].max &&
           (i == S_BOW_AIM || i == S_ZOOM_DELAY || i == S_ZOOM_MAX || v == (int)v);
}

/* Hands a setting to the HUD script, once config is up (scripts_told). */
static void tell_script(int i)
{
    if (scripts_told && settings[i].script)
        config_set(settings[i].script, 1, (INT64)lround(SET(i)));
}

static void tell_scripts(void)
{
    scripts_told = 1;
    for (int i = 0; i < S_COUNT; i++)
        tell_script(i);
}

static char cfg_buf[2][4096];
static char *volatile cfg_text = cfg_buf[0]; /* thief_mousefix.cfg as it is to be: always a whole one */

/* Into the buffer not published, then published: DllMain on another thread never reads half of one. */
static void format_settings(void)
{
    char *t = cfg_text == cfg_buf[0] ? cfg_buf[1] : cfg_buf[0];
    int n = 0;
    for (int i = 0; i < S_COUNT; i++)
        n = append(t, sizeof cfg_buf[0], n, "%s %g\n", settings[i].key, i == S_KEYS_SET && keys_unsaved ? 0 : SET(i));
    InterlockedExchangePointer((void *volatile *)&cfg_text, t);
}

/* cfg_text to thief_mousefix.cfg: written beside it, then moved over it. Win32 calls only: this also
   runs at process exit, where the C runtime's locks may be held by threads already gone. */
static int write_cfg(void)
{
    static WCHAR tmp[sizeof cfg_path / sizeof *cfg_path + 8];
    const char *text = cfg_text;
    DWORD n = (DWORD)strlen(text), written = 0;
    HANDLE f;
    BOOL ok;

    if (!cfg_path[0])
        return 0;
    lstrcpyW(tmp, cfg_path);
    lstrcatW(tmp, L".new");
    f = CreateFileW(tmp, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (f == INVALID_HANDLE_VALUE)
        return 0;
    ok = WriteFile(f, text, n, &written, NULL) && written == n;
    ok = CloseHandle(f) && ok;
    return ok && MoveFileExW(tmp, cfg_path, MOVEFILE_REPLACE_EXISTING);
}

/* Each frame, from the mouse poll (menus included): writes thief_mousefix.cfg 0.5 s after the last
   change, so a dragged slider is one write, and leaving the menu by any way loses nothing. A quit
   sooner than that writes it in hook_sdl_quit, or failing that in DllMain. */
static void save_when_due(LONGLONG t)
{
    if (!save_due || t < save_due)
        return;
    save_due = 0;
    log_line("settings %s\n", write_cfg() ? "saved" : "not saved: could not write thief_mousefix.cfg");
}

static void (*real_sdl_quit)(void);

/* Stands in for SDL_Quit in the exe's import table: the game's normal quit, on its main thread. */
static void hook_sdl_quit(void)
{
    if (keys_unsaved) { /* the game has written user.bnd by now, its default keys with it */
        keys_unsaved = 0;
        format_settings();
        if (!save_due)
            save_due = now_ticks();
    }
    save_when_due(save_due);
    real_sdl_quit();
}

/* The last chance, for a quit that skips SDL_Quit: ExitProcess from anywhere. Not TerminateProcess. */
BOOL WINAPI DllMain(HINSTANCE self, DWORD reason, LPVOID reserved)
{
    (void)self, (void)reserved;
    if (reason == DLL_PROCESS_DETACH && save_due) {
        save_due = 0;
        write_cfg();
    }
    return TRUE;
}

static void apply_setting(int i, double v)
{
    if (SET(i) == v)
        return; /* a control reporting the value it was given */
    settings[i].value = v;
    if (i == S_BLOCK_TOGGLE && !v && block_latched)
        release_block(); /* the toggle's block would wait for a press the game now passes on */
    if (i == S_BOW_AIM_TOGGLE && !v && aim_latched) {
        aim_latched = 0;
        orig_use(name_use, cmd_up, 0); /* the release the toggle kept */
    }
    if (i == S_CREEP_TOGGLE && !v && creep_on)
        set_creep(0, 0);
    if (i == S_LEAN_TOGGLE && !v && lean_held >= 0)
        release_lean();
    tell_script(i);
    log_line("%s %g\n", settings[i].key, v);
    format_settings(); /* before save_due: DllMain may write it any time after */
    save_due = now_ticks() + idle_ticks / 2;
}

/* key=value from the menu: used from the next frame on, and saved soon after. reset=1 is Reset to
   Defaults: every Mod Settings value; bow_aim_sensitivity is on the Controls page and stays. */
static void menu_setting(const char *text)
{
    const char *eq = strchr(text, '=');
    char key[40], *end = NULL;
    double v = 0;
    int i = -1;

    if (!strcmp(text, "reset=1")) {
        for (i = 0; i < S_COUNT; i++)
            if (i != S_BOW_AIM && i != S_KEYS_SET)
                apply_setting(i, defaults[i]);
        log_line("Mod Settings reset to defaults\n");
        format_settings();
        save_due = now_ticks() + idle_ticks / 2;
        return;
    }
    if (eq && (size_t)(eq - text) < sizeof key) {
        memcpy(key, text, eq - text);
        key[eq - text] = 0;
        i = find_setting(key);
        v = strtod(eq + 1, &end);
    }
    if (i < 0 || end == eq + 1 || *end || !valid_setting(i, v)) {
        log_line("menu setting ignored: \"%.40s\"\n", text);
        return;
    }
    apply_setting(i, v);
}

static MenuFile *hook_rml_open(void *self, const MsvcString *path)
{
    const char *p = path->cap > 15 ? path->u.ptr : path->u.buf;
    size_t n = path->size;
    MenuFile *f;

    if (!options_status && !scripts_told)
        tell_scripts(); /* config is up by the first menu */
    if (n > sizeof SETTING_DOC - 1 && !strncmp(p, SETTING_DOC, sizeof SETTING_DOC - 1)) {
        menu_setting(p + sizeof SETTING_DOC - 1);
        return NULL;
    }
    for (int i = 0; i < (int)(sizeof pages / sizeof *pages) && !options_status; i++)
        if (n >= strlen(pages[i].name) && !_stricmp(p + n - strlen(pages[i].name), pages[i].name))
            return open_page(self, i, p, n);
    f = real_rml_open(self, path);
    if (f && f->data && f->len > 0 && n > 4 && !_stricmp(p + n - 4, ".rml"))
        log_line("menu %s: %d rows edited\n", p, edit_menu(f));
    return f;
}

static void hook_rml_close(void *self, MenuFile *f)
{
    char *text = NULL;

    AcquireSRWLockExclusive(&menu_lock);
    for (int i = 0; f && i < (int)(sizeof edited_files / sizeof *edited_files); i++)
        if (edited_files[i].file == f) {
            text = edited_files[i].text;
            edited_files[i].file = NULL;
            break;
        }
    ReleaseSRWLockExclusive(&menu_lock);
    real_rml_close(self, f);
    free(text);
}

/* Logs the Windows error code of the call that just failed; returns why for the status line. */
static const char *win_error(const char *why)
{
    log_line("%s: Windows error %lu\n", why, GetLastError());
    return why;
}

/* 14-byte absolute jump thunks within rel32 reach of the exe. */
static BYTE *alloc_near(BYTE *base, SIZE_T size)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    ULONG_PTR start = ((ULONG_PTR)base + nt->OptionalHeader.SizeOfImage + 0xffff) & ~(ULONG_PTR)0xffff;
    for (ULONG_PTR a = start; a < start + 0x40000000; a += 0x10000) {
        void *p = VirtualAlloc((void *)a, size, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE);
        if (p)
            return p;
    }
    return NULL;
}

/* Import address table slot of dll!name in module mod, or NULL. */
static void **find_import(BYTE *mod, const char *dll, const char *name)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(mod + ((IMAGE_DOS_HEADER *)mod)->e_lfanew);
    IMAGE_DATA_DIRECTORY dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress)
        return NULL;
    for (IMAGE_IMPORT_DESCRIPTOR *d = (IMAGE_IMPORT_DESCRIPTOR *)(mod + dir.VirtualAddress); d->Name; d++) {
        IMAGE_THUNK_DATA *names = (IMAGE_THUNK_DATA *)(mod + (d->OriginalFirstThunk ? d->OriginalFirstThunk
                                                                                    : d->FirstThunk));
        if (_stricmp((const char *)(mod + d->Name), dll))
            continue;
        for (int i = 0; names[i].u1.AddressOfData; i++)
            if (!IMAGE_SNAP_BY_ORDINAL(names[i].u1.Ordinal) &&
                !strcmp((const char *)((IMAGE_IMPORT_BY_NAME *)(mod + names[i].u1.AddressOfData))->Name, name))
                return (void **)(mod + d->FirstThunk) + i;
    }
    return NULL;
}

/* Points a patch site (len bytes of whole instructions) at target through a 14-byte jump thunk: op
   0xe8 calls the thunk (the site's caller returns there), 0xe9 jumps (target returns for the site). */
static const char *patch_site(BYTE *site, size_t len, BYTE op, BYTE *thunk, void *target)
{
    LONGLONG rel = thunk - (site + 5);
    DWORD old;

    if (rel != (INT32)rel)
        return "thunk out of rel32 range";
    thunk[0] = 0xff; /* jmp *0(%rip) */
    thunk[1] = 0x25;
    memset(thunk + 2, 0, 4);
    memcpy(thunk + 6, &target, 8);
    if (!VirtualProtect(site, len, PAGE_EXECUTE_READWRITE, &old))
        return win_error("VirtualProtect failed");
    site[0] = op;
    memcpy(site + 1, &(INT32){(INT32)rel}, 4);
    memset(site + 5, 0x90, len - 5);
    VirtualProtect(site, len, old, &old);
    FlushInstructionCache(GetCurrentProcess(), site, len);
    return NULL;
}

/* Writes n bytes of code at site. */
static const char *poke(BYTE *site, const char *code, size_t n)
{
    DWORD old;

    if (!VirtualProtect(site, n, PAGE_EXECUTE_READWRITE, &old))
        return win_error("VirtualProtect failed");
    memcpy(site, code, n);
    VirtualProtect(site, n, old, &old);
    FlushInstructionCache(GetCurrentProcess(), site, n);
    return NULL;
}

/* ---- Finding the game ---- */

#define SIG_MAX 400 /* bytes in the longest signature */
#define MAX_FIELD 0x1000 /* a field's offset is below this */

static int parse_sig(const char *text, BYTE *bytes, BYTE *fixed)
{
    int n = 0;
    for (const char *t = text; *t && n < SIG_MAX; t += t[2] ? 3 : 2, n++) {
        fixed[n] = t[0] != '?';
        bytes[n] = fixed[n] ? (BYTE)strtoul((char[3]){t[0], t[1], 0}, NULL, 16) : 0;
    }
    return n;
}

/* Finds every signature in text[0..n) in one pass: count[i] matches, at[i] the first. Each signature
   is filed under its first two fixed bytes in a row, so a position is tried only against the few
   signatures with those bytes there. */
static void scan_text(const BYTE *text, size_t n, BYTE *at[SIG_COUNT], int count[SIG_COUNT])
{
    static BYTE bytes[SIG_COUNT][SIG_MAX], fixed[SIG_COUNT][SIG_MAX];
    static short head[0x10000];
    short next[SIG_COUNT];
    int len[SIG_COUNT], key[SIG_COUNT];

    memset(head, 0xff, sizeof head);
    for (int i = 0; i < SIG_COUNT; i++) {
        len[i] = parse_sig(signatures[i].sig, bytes[i], fixed[i]);
        for (key[i] = 0; key[i] + 1 < len[i] && !(fixed[i][key[i]] && fixed[i][key[i] + 1]); key[i]++)
            ;
        int k = bytes[i][key[i]] | bytes[i][key[i] + 1] << 8;
        next[i] = head[k], head[k] = (short)i;
        count[i] = 0, at[i] = NULL;
    }
    for (size_t p = 0; p + 1 < n; p++)
        for (int i = head[text[p] | text[p + 1] << 8]; i >= 0; i = next[i]) {
            const BYTE *t = text + p - key[i];
            int j = 0;
            if (p < (size_t)key[i] || p - key[i] + len[i] > n)
                continue;
            while (j < len[i] && (!fixed[i][j] || t[j] == bytes[i][j]))
                j++;
            if (j == len[i] && !count[i]++)
                at[i] = (BYTE *)t;
        }
}

static IMAGE_SECTION_HEADER *section_of(BYTE *base, DWORD rva)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_SECTION_HEADER *s = IMAGE_FIRST_SECTION(nt);
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++)
        if (rva >= s[i].VirtualAddress && rva < s[i].VirtualAddress + s[i].Misc.VirtualSize)
            return &s[i];
    return NULL;
}

static int in_code(BYTE *base, DWORD rva)
{
    IMAGE_SECTION_HEADER *s = section_of(base, rva);
    return s && (s->Characteristics & IMAGE_SCN_MEM_EXECUTE);
}

static int in_data(BYTE *base, DWORD rva)
{
    IMAGE_SECTION_HEADER *s = section_of(base, rva);
    return s && (s->Characteristics & IMAGE_SCN_MEM_READ) && !(s->Characteristics & IMAGE_SCN_MEM_EXECUTE);
}

/* The one 8-aligned pointer in the exe's data sections with want[0] at slot a and want[1] at slot b
   (in pointers from it), or NULL; n is how many there are. */
static void **find_pointers(BYTE *base, int a, const void *want_a, int b, const void *want_b, int *n)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_SECTION_HEADER *s = IMAGE_FIRST_SECTION(nt);
    void **hit = NULL;

    *n = 0;
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++) {
        if (!in_data(base, s[i].VirtualAddress))
            continue;
        void **p = (void **)(base + s[i].VirtualAddress), **end = p + s[i].Misc.VirtualSize / sizeof *p;
        for (; p + b < end; p++)
            if (p[a] == want_a && (!want_b || p[b] == want_b))
                hit = p, ++*n;
    }
    return *n == 1 ? hit : NULL;
}

/* The bow's 'bowpull' mode record: name pointer at +0x28, head_speed at +0x34; 6144 there is what
   tells a drawn bow by its turn divisor. Returns whether there is exactly one, with that speed. */
static int bow_pull_ok(BYTE *base)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_SECTION_HEADER *s = IMAGE_FIRST_SECTION(nt);
    const BYTE *name = NULL;
    int names = 0, records;
    void **rec;

    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++) {
        if (!in_data(base, s[i].VirtualAddress))
            continue;
        const BYTE *p = base + s[i].VirtualAddress, *end = p + s[i].Misc.VirtualSize - 8;
        for (; (p = memchr(p, 'b', end - p)); p++)
            if (!memcmp(p, "bowpull", 8) && !p[-1])
                name = p, names++;
    }
    rec = names == 1 ? find_pointers(base, 0, name, 0, NULL, &records) : NULL;
    if (!rec || *(const int *)((BYTE *)rec + 0xc) != BOW_PULL_SPEED) {
        log_line("bow mode record 'bowpull': %d names, %s, expected one with head_speed %d\n", names,
                 rec ? "head_speed differs" : "no single record", BOW_PULL_SPEED);
        return 0;
    }
    return 1;
}

/* Finds every signature and the values they give; returns how many of those in [from, to) failed
   (each is logged). */
static int resolve(BYTE *base, int from, int to)
{
    static int count[SIG_COUNT], scanned;
    int bad = 0, moved = 0;

    if (!scanned) {
        IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
        IMAGE_SECTION_HEADER *s = IMAGE_FIRST_SECTION(nt), *text = NULL;
        for (int i = 0; i < nt->FileHeader.NumberOfSections; i++)
            if (!memcmp(s[i].Name, ".text", 6))
                text = &s[i];
        if (!text) {
            log_line("the game exe has no .text section\n");
            return to - from;
        }
        scan_text(base + text->VirtualAddress, text->Misc.VirtualSize, sig_at, count);
        scanned = 1;
    }
    for (int i = from; i < to; i++) {
        const Signature *g = &signatures[i];
        int ok = count[i] == 1;
        if (ok && g->at < 0) {
            sig_rva[i] = (DWORD)(sig_at[i] - base);
        } else if (ok) {
            BYTE *insn = sig_at[i] + g->at;
            if (g->len <= 4) {
                INT32 off = g->len == 1 ? *(INT8 *)(insn + g->disp) : *(INT32 *)(insn + g->disp);
                sig_rva[i] = (DWORD)off;
                if (!(ok = off > -MAX_FIELD && off < MAX_FIELD))
                    log_line("signature %s: offset %ld is not that of a field\n", g->name, (long)off);
            } else {
                int code = i == SIG_SETUP_INPUT_CALL || i == SIG_CAPTURE_FILTER || i == SIG_MODE_MAKE ||
                           i == SIG_MODE_MAKE_INIT;
                sig_rva[i] = (DWORD)(insn + g->len + *(INT32 *)(insn + g->disp) - base);
                if (!(ok = code ? in_code(base, sig_rva[i]) : in_data(base, sig_rva[i])))
                    log_line("signature %s: RVA 0x%lx is not in a %s section\n", g->name, sig_rva[i],
                             code ? "code" : "data");
            }
        } else {
            log_line("signature %s: %d matches, expected 1\n", g->name, count[i]);
        }
        if (ok && sig_rva[i] != g->known)
            log_line("signature %s: RVA 0x%lx (build 27330325: 0x%lx)\n", g->name, sig_rva[i], g->known), moved++;
        bad += !ok;
    }
    log_line("signatures %d-%d: %d found once, %d moved since build 27330325\n", from, to - 1, to - from - bad,
             moved);
    return bad;
}

/* The flags read by short signatures are where the functions that set them are: the climb flag is
   written inside the climb state, and the input lock is the one forward's handler checks. */
static int flags_ok(void)
{
    BYTE *climb = sig_at[SIG_CLIMB_STATE];
    return sig_at[SIG_CLIMBING] > climb && sig_at[SIG_CLIMBING] < climb + CLIMB_STATE_LEN &&
           sig_at[SIG_INPUT_LOCK] == sig_at[SIG_CMD_FORWARD];
}

/* The player mode's layout, as the code that uses it has it: both calls make it with the same function,
   and the four byte fields the module reads and writes are distinct and inside what is allocated, past
   the int at +0x24 (the mode number, checked by the movement commands' signatures). */
static int mode_ok(void)
{
    const DWORD f[] = {MODE_JUMP, MODE_SLOW, MODE_FAST, MODE_LEANING};

    if (sig_rva[SIG_MODE_MAKE] != sig_rva[SIG_MODE_MAKE_INIT] || MODE_SIZE > 0x400)
        return 0;
    for (size_t i = 0; i < sizeof f / sizeof *f; i++) {
        if (f[i] < 0x28 || f[i] >= MODE_SIZE)
            return 0;
        for (size_t j = 0; j < i; j++)
            if (f[i] == f[j])
                return 0;
    }
    return 1;
}

/* Whether the protection of n bytes at p can be made prot (it is put back at once). install and
   install_options ask this of every place they write to before the first write, so a failure leaves
   the game as it was instead of half patched. */
static int can_protect(void *p, size_t n, DWORD prot)
{
    DWORD old;
    return VirtualProtect(p, n, prot, &old) && VirtualProtect(p, n, old, &old);
}

/* Gameplay options whose command handlers the module wraps: table, name, handler, hook. */
static const struct {
    int table;
    const char *name;
    int handler;
    CmdFn hook, *orig;
} option_cmds[] = {
    {SIG_WEAPON_CMDS, "block", SIG_CMD_BLOCK, hook_block, &orig_block},
    {SIG_WEAPON_CMDS, "use_weapon", SIG_CMD_USE, hook_use, &orig_use},
    {SIG_MAIN_CMDS, "jump", SIG_CMD_JUMP, hook_jump, &orig_jump},
    {SIG_MAIN_CMDS, "leanleft", SIG_CMD_LEANLEFT, hook_lean_left, &orig_lean[0]},
    {SIG_MAIN_CMDS, "leanright", SIG_CMD_LEANRIGHT, hook_lean_right, &orig_lean[1]},
    {SIG_MAIN_CMDS, "leanforward", SIG_CMD_LEANFORWARD, hook_lean_forward, &orig_lean[2]},
    {SIG_MAIN_CMDS, "creepon", SIG_CMD_CREEPON, hook_creep, &orig_creep},
    {SIG_MAIN_CMDS, "forward", SIG_CMD_FORWARD, hook_forward, &orig_forward},
    {SIG_MAIN_CMDS, "joyforward", SIG_CMD_JOYFORWARD, hook_joyforward, &orig_joyforward},
    {SIG_MAIN_CMDS, "runon", SIG_CMD_RUNON, hook_runon, &orig_runon},
};
/* In the signatures' code: the binder's filter call, the jumps past the -skipmovies checks. */
#define CAPTURE_SITE 0x1e  /* call rax; test eax, eax; je: 10 bytes */
#define CAPTURE_KEEP_AT 7  /* past an or with the modifier of a key pressed */
#define MOVIE_JUMP 0x16    /* logos: je to their queue (2 bytes); intro: jne past it */
#define OPTION_CMDS (sizeof option_cmds / sizeof *option_cmds)

/* The handler slot of a command table entry, or NULL. */
static CmdFn *command_slot(BYTE *table, const char *name)
{
    for (int i = 0; i < 256 && table[0x98 * i]; i++)
        if (!strncmp((const char *)table + 0x98 * i, name, 32))
            return (CmdFn *)(table + 0x98 * i + 0x68);
    return NULL;
}

/* Skip Intro Logos and Skip Intro Movie. A video that still plays is no reason to turn the rest off. */
static void skip_movies(void)
{
    const char *why;

    if (SET(S_SKIP_LOGOS) && (why = poke(sig_at[SIG_SKIP_LOGOS] + MOVIE_JUMP, "\x90\x90", 2)))
        log_line("startup logos not skipped: %s\n", why);
    if (SET(S_SKIP_INTRO) && (why = poke(sig_at[SIG_SKIP_INTRO] + MOVIE_JUMP, "\xeb", 1)))
        log_line("intro movie not skipped: %s\n", why);
}

/* The gameplay options; NULL if active, else why not (the mouse patches do not depend on them). Six
   thunks go at thunks. */
static const char *install_options(BYTE *base, BYTE *thunks)
{
    CmdFn *slots[OPTION_CMDS];
    BYTE **binder_vtbl;
    void **bow_vtbl;
    const char *why;
    DWORD old;
    int differ = resolve(base, SIG_FIRST_OPTION, SIG_COUNT), n;

    if (differ)
        return "game code not found (game updated?), gameplay options off";
    binder_vtbl = (BYTE **)(base + sig_rva[SIG_BINDER_VTBL]);
    bow_vtbl = find_pointers(base, 7, sig_at[SIG_BOW_EQUIPPED], 10, sig_at[SIG_BOW_ABORT], &n);
    if (binder_vtbl[22] != sig_at[SIG_BINDER_ADD] || binder_vtbl[31] != sig_at[SIG_BINDER_FIRST] || !bow_vtbl ||
        base + sig_rva[SIG_SETUP_INPUT_CALL] != sig_at[SIG_MAIN_CMDS] || !flags_ok() || !mode_ok())
        log_line("vtables: binder [22] RVA 0x%llx, expected 0x%lx; binder [31] RVA 0x%llx, expected 0x%lx; "
                 "%d Bow vtables; input setup at RVA 0x%lx, expected 0x%llx; climb flag at +0x%llx in the "
                 "climb state, input lock in forward: %d\n",
                 (long long)(binder_vtbl[22] - base), sig_rva[SIG_BINDER_ADD],
                 (long long)(binder_vtbl[31] - base), sig_rva[SIG_BINDER_FIRST], n, sig_rva[SIG_SETUP_INPUT_CALL],
                 (long long)(sig_at[SIG_MAIN_CMDS] - base), (long long)(sig_at[SIG_CLIMBING] - sig_at[SIG_CLIMB_STATE]),
                 sig_at[SIG_INPUT_LOCK] == sig_at[SIG_CMD_FORWARD]),
            log_line("player mode: made at RVAs 0x%lx and 0x%lx, %lu bytes, fields jump +0x%lx, slow +0x%lx, "
                     "fast +0x%lx, leaning +0x%lx\n", sig_rva[SIG_MODE_MAKE], sig_rva[SIG_MODE_MAKE_INIT], MODE_SIZE,
                     MODE_JUMP, MODE_SLOW, MODE_FAST, MODE_LEANING),
            differ = 1;
    for (size_t i = 0; i < OPTION_CMDS; i++) {
        slots[i] = command_slot(base + sig_rva[option_cmds[i].table], option_cmds[i].name);
        if (!slots[i] || (BYTE *)*slots[i] != sig_at[option_cmds[i].handler])
            log_line("command %s: handler RVA 0x%llx, expected 0x%lx\n", option_cmds[i].name,
                     slots[i] ? (long long)((BYTE *)*slots[i] - base) : -1LL, sig_rva[option_cmds[i].handler]),
                differ = 1;
    }
    if (differ)
        return "game code differs (game updated?), gameplay options off";
    for (size_t i = 0; i < OPTION_CMDS; i++)
        if (!can_protect(slots[i], sizeof *slots[i], PAGE_READWRITE))
            return win_error("VirtualProtect failed on a command table, gameplay options off");
    {
        BYTE *code[] = {sig_at[SIG_SETUP_INPUT_CALL], sig_at[SIG_BOW_ZOOM_FN], sig_at[SIG_CLIMB_GRAB],
                        sig_at[SIG_CAPTURE_FILTER] + CAPTURE_SITE, sig_at[SIG_MODE_MAKE], sig_at[SIG_MODE_MAKE_INIT],
                        sig_at[SIG_SKIP_LOGOS] + MOVIE_JUMP, sig_at[SIG_SKIP_INTRO] + MOVIE_JUMP};
        for (size_t i = 0; i < sizeof code / sizeof *code; i++)
            if (!can_protect(code[i], 10, PAGE_EXECUTE_READWRITE))
                return win_error("VirtualProtect failed on the game's code, gameplay options off");
    }

    exe = base;
    make_mode = (void (*)(void))(base + sig_rva[SIG_MODE_MAKE]);
    bow_vtbl_rva = (DWORD)((BYTE *)bow_vtbl - base);
    setup_input = (void (*)(void))(base + sig_rva[SIG_SETUP_INPUT_CALL]);
    config_set = (void (*)(const char *, int, INT64))sig_at[SIG_CONFIG_SET];
    on_ground = (int (*)(int))sig_at[SIG_ON_GROUND];
    climb_state = (void (*)(void))sig_at[SIG_CLIMB_STATE];
    climb_break = (void (*)(int, int, int))sig_at[SIG_CLIMB_BREAK];
    strcpy((char *)mod_cmds[0], "mousefix_zoom");
    strcpy((char *)mod_cmds[0] + 0x20, "0"); /* its value, as the engine's own entries have */
    memcpy(mod_cmds[0] + 0x68, &(CmdFn){zoom_command}, sizeof(CmdFn));
    strcpy((char *)mod_cmds[1], "mousefix_detach");
    strcpy((char *)mod_cmds[1] + 0x20, "0");
    memcpy(mod_cmds[1] + 0x68, &(CmdFn){detach_command}, sizeof(CmdFn));
    grab_resume = sig_at[SIG_CLIMB_GRAB] + 6;
    bind_redraw = (void (*)(void *))sig_at[SIG_BIND_REDRAW];
    capture_bind = sig_at[SIG_CAPTURE_FILTER] + CAPTURE_SITE + 10;
    capture_end = base + sig_rva[SIG_CAPTURE_FILTER];
    capture_keep = sig_at[SIG_CAPTURE_KEEP] + CAPTURE_KEEP_AT;
    capture_name = (int)sig_rva[SIG_CAPTURE_NAME];
    capture_mods = (int)sig_rva[SIG_CAPTURE_MODS];
    for (size_t i = 0; i < OPTION_CMDS; i++) {
        if (!VirtualProtect(slots[i], sizeof *slots[i], PAGE_READWRITE, &old))
            return win_error("VirtualProtect failed on a command table, gameplay options off");
        *option_cmds[i].orig = *slots[i];
        *slots[i] = option_cmds[i].hook;
        VirtualProtect(slots[i], sizeof *slots[i], old, &old);
    }
    if ((why = patch_site(sig_at[SIG_SETUP_INPUT_CALL], 5, 0xe8, thunks, (void *)hook_setup_input)) ||
        (why = patch_site(sig_at[SIG_BOW_ZOOM_FN], 7, 0xe9, thunks + 16, (void *)bow_zoom)) ||
        (why = patch_site(sig_at[SIG_CLIMB_GRAB], 6, 0xe9, thunks + 32, (void *)grab_tramp)) ||
        (why = patch_site(sig_at[SIG_CAPTURE_FILTER] + CAPTURE_SITE, 10, 0xe9, thunks + 48, (void *)capture_tramp)) ||
        (why = patch_site(sig_at[SIG_MODE_MAKE], 5, 0xe8, thunks + 64, (void *)hook_make_mode)) ||
        (why = patch_site(sig_at[SIG_MODE_MAKE_INIT], 5, 0xe8, thunks + 80, (void *)hook_make_mode)))
        return why; /* only a rel32 reach, which install ruled out: the protections were checked above */
    skip_movies();
    return NULL;
}

static const char *install(void)
{
    BYTE *base = (BYTE *)GetModuleHandleW(NULL);
    HMODULE sdl = GetModuleHandleW(L"SDL3.dll");
    void *targets[SITE_COUNT] = {(void *)hook_get_relative, (void *)axis_x_tramp,
                                 (void *)axis_y_tramp, (void *)turn_tramp, (void *)fov_tramp};
    void **rml_slots, **raw_slot, **quit_slot;
    float *zoom;
    BYTE *thunks;
    DWORD old;

    if (!sdl)
        return "SDL3.dll not loaded";
    real_get_relative = (GetRelativeFn)(void *)GetProcAddress(sdl, "SDL_GetRelativeMouseState");
    if (!(raw_slot = find_import((BYTE *)sdl, "USER32.dll", "GetRawInputBuffer")))
        return "SDL3.dll does not import GetRawInputBuffer (SDL updated?)";
    if (resolve(base, 0, SIG_FIRST_OPTION))
        return "game code not found (game updated, or patched already by another copy of this mod), "
               "nothing patched";
    rml_slots = (void **)(base + sig_rva[SIG_RML_VTBL]) + 1; /* RmlUi FileInterface Open, Close */
    zoom = (float *)(base + sig_rva[SIG_ZOOM]);
    if (!real_get_relative || *(void **)(base + sig_rva[SIG_POLL]) != (void *)real_get_relative) {
        log_line("import slot at RVA 0x%lx holds %p, SDL_GetRelativeMouseState is %p\n", sig_rva[SIG_POLL],
                 *(void **)(base + sig_rva[SIG_POLL]), (void *)real_get_relative);
        return "SDL_GetRelativeMouseState import not where expected (game updated?), nothing patched";
    }
    if (rml_slots[0] != sig_at[SIG_RML_OPEN] || rml_slots[1] != sig_at[SIG_RML_CLOSE] ||
        *(const double *)(base + sig_rva[SIG_FOV]) != 1.0 || !bow_pull_ok(base)) {
        log_line("menu file table: Open, Close at RVAs 0x%llx 0x%llx, expected 0x%lx 0x%lx; set_fov loads %g, "
                 "expected 1\n", (long long)((BYTE *)rml_slots[0] - base), (long long)((BYTE *)rml_slots[1] - base),
                 sig_rva[SIG_RML_OPEN], sig_rva[SIG_RML_CLOSE], *(const double *)(base + sig_rva[SIG_FOV]));
        return "game code differs (game updated?), nothing patched";
    }
    head_speed = (const int *)(base + sig_rva[SIG_TURN_DIVISOR]); /* before the turn patch, which reads it */
    if (!(thunks = alloc_near(base, 0x1000)))
        return win_error("no memory near the exe for thunks");
    /* patch_site fails only on rel32 reach or VirtualProtect: rule out reach before anything is written */
    if ((ULONG_PTR)(thunks + 0x1000 - base) > 0x7fff0000)
        return "thunks out of rel32 range, nothing patched";
    if (!can_protect(rml_slots, 2 * sizeof *rml_slots, PAGE_READWRITE) ||
        !can_protect(raw_slot, sizeof *raw_slot, PAGE_READWRITE))
        return win_error("VirtualProtect failed on an import or menu table, nothing patched");
    for (int i = 0; i < SITE_COUNT; i++)
        if (!can_protect(sig_at[site_sig[i]], site_len[i], PAGE_EXECUTE_READWRITE))
            return win_error("VirtualProtect failed on a mouse site, nothing patched");
    real_rml_open = (RmlOpenFn)rml_slots[0];
    real_rml_close = (RmlCloseFn)rml_slots[1];
    if (!VirtualProtect(rml_slots, 2 * sizeof *rml_slots, PAGE_READWRITE, &old))
        return win_error("VirtualProtect failed on the menu file table, nothing patched");
    InterlockedExchangePointer(&rml_slots[1], (void *)hook_rml_close); /* before Open: Close must know */
    InterlockedExchangePointer(&rml_slots[0], (void *)hook_rml_open);
    VirtualProtect(rml_slots, 2 * sizeof *rml_slots, old, &old);

    for (int i = 0; i < SITE_COUNT; i++) {
        const char *why = patch_site(sig_at[site_sig[i]], site_len[i], 0xe8, thunks + 16 * i, targets[i]);
        if (why) {
            log_line("%s: the menu hooks and %d of %d mouse sites are patched\n", site_names[i], i, SITE_COUNT);
            return why;
        }
    }
    options_status = install_options(base, thunks + 16 * SITE_COUNT);
    if (!VirtualProtect(thunks, 0x1000, PAGE_EXECUTE_READ, &old))
        win_error("VirtualProtect failed on the thunks (they stay writable)");
    /* The zoom already there needs the same factor: set_fov's, when it ran before this (it runs at
       renderer start only if the config sets fov), or the default 1.0 (fov 90). */
    if (dbg)
        fprintf(dbg, "F %.7g %.7g\n", *zoom, *zoom * (float)fov_zoom_scale);
    *zoom *= (float)fov_zoom_scale;

    if ((quit_slot = find_import(base, "SDL3.dll", "SDL_Quit")) &&
        VirtualProtect(quit_slot, sizeof *quit_slot, PAGE_READWRITE, &old)) {
        real_sdl_quit = (void (*)(void))*quit_slot;
        InterlockedExchangePointer(quit_slot, (void *)hook_sdl_quit);
        VirtualProtect(quit_slot, sizeof *quit_slot, old, &old);
    } else {
        log_line("SDL_Quit import not found: settings changed just before a quit are saved at process exit\n");
    }
    real_get_raw_input_buffer = (GetRawInputBufferFn)*raw_slot;
    if (!VirtualProtect(raw_slot, sizeof *raw_slot, PAGE_READWRITE, &old))
        return win_error("VirtualProtect failed on SDL3's import table (mouse patches are active)");
    InterlockedExchangePointer(raw_slot, (void *)hook_get_raw_input_buffer);
    VirtualProtect(raw_slot, sizeof *raw_slot, old, &old);
    return NULL;
}

/* The engine's own log needs monolog enabled, so the mod writes thief_mousefix.log next to this DLL,
   anew each run. thief_mousefix.cfg goes there too. */
static void open_log(void)
{
    extern IMAGE_DOS_HEADER __ImageBase;
    static WCHAR path[32768];
    WCHAR *dir_end = NULL;
    DWORD max = sizeof path / sizeof *path - 40, n = GetModuleFileNameW((HMODULE)&__ImageBase, path, max);

    for (DWORD i = 0; n < max && i < n; i++)
        if (path[i] == L'\\' || path[i] == L'/')
            dir_end = path + i + 1;
    if (!dir_end) {
        OutputDebugStringA("thief_mousefix: could not get the DLL's path: no log, no thief_mousefix.cfg\n");
        return;
    }
    wcscpy(dir_end, L"thief_mousefix.cfg");
    wcscpy(cfg_path, path);
    wcscpy(dir_end, L"thief_mousefix.log");
    if ((log_file = _wfopen(path, L"w")))
        setvbuf(log_file, NULL, _IONBF, 0);
}

/* thief_mousefix.cfg: "key value" lines, written by the menu. A line it cannot use (unknown key, value
   out of range) is logged, and that setting keeps its default. */
static void load_settings(void)
{
    FILE *f = cfg_path[0] ? _wfopen(cfg_path, L"r") : NULL;
    char line[128], key[64], text[1024];
    double v;
    int i, used = 0;

    while (f && fgets(line, sizeof line, f)) {
        if (!strchr(line, '\n') && !feof(f)) { /* too long for any setting: skip the rest of it */
            int c;
            while ((c = fgetc(f)) != EOF && c != '\n')
                ;
            log_line("thief_mousefix.cfg: ignored a line over %d characters\n", (int)sizeof line - 2);
            continue;
        }
        if (sscanf(line, "%63s %lf", key, &v) == 2 && (i = find_setting(key)) >= 0 && valid_setting(i, v))
            settings[i].value = v;
        else if (strspn(line, " \t\r\n") < strlen(line))
            log_line("thief_mousefix.cfg: ignored %.60s%s", line, strchr(line, '\n') ? "" : "\n");
    }
    for (i = 0; i < S_COUNT; i++) {
        int n = snprintf(text + used, sizeof text - used, "%s%s %g", i ? ", " : "", settings[i].key, SET(i));
        if (n < 0 || used + n >= (int)sizeof text)
            break;
        used += n;
    }
    text[used] = 0;
    log_line("settings (%s): %s\n", f ? "thief_mousefix.cfg" : "defaults, no thief_mousefix.cfg", text);
    if (f)
        fclose(f);
}

/* What the mod runs on: Windows (or Wine) version, the game exe's build, SDL, and which dxgi.dll the
   game loaded (the mod's own one starts it with the game). */
static void log_system(void)
{
    typedef LONG(WINAPI * RtlGetVersionFn)(OSVERSIONINFOW * info);
    HMODULE ntdll = GetModuleHandleW(L"ntdll.dll"), sdl = GetModuleHandleW(L"SDL3.dll"),
            dxgi = GetModuleHandleW(L"dxgi.dll");
    RtlGetVersionFn get_version = (RtlGetVersionFn)(void *)GetProcAddress(ntdll, "RtlGetVersion");
    const char *(*wine_version)(void) = (const char *(*)(void))(void *)GetProcAddress(ntdll, "wine_get_version");
    int (*sdl_version)(void) = sdl ? (int (*)(void))(void *)GetProcAddress(sdl, "SDL_GetVersion") : NULL;
    BYTE *exe = (BYTE *)GetModuleHandleW(NULL);
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(exe + ((IMAGE_DOS_HEADER *)exe)->e_lfanew);
    OSVERSIONINFOW os = {.dwOSVersionInfoSize = sizeof os};
    WIN32_FILE_ATTRIBUTE_DATA file = {0};
    WCHAR path[MAX_PATH] = L"";
    char text[3 * MAX_PATH];
    int v = sdl_version ? sdl_version() : 0;

    if (get_version && !get_version(&os))
        log_line("Windows %lu.%lu build %lu%s%s\n", os.dwMajorVersion, os.dwMinorVersion, os.dwBuildNumber,
                 wine_version ? ", Wine " : "", wine_version ? wine_version() : "");
    GetModuleFileNameW(NULL, path, MAX_PATH);
    GetFileAttributesExW(path, GetFileExInfoStandard, &file);
    log_line("game %s: %lu bytes, PE time stamp 0x%08lx, SDL %d.%d.%d\n", log_path(path, text, sizeof text),
             file.nFileSizeLow, nt->FileHeader.TimeDateStamp, v / 1000000, v / 1000 % 1000, v % 1000);
    if (dxgi && GetModuleFileNameW(dxgi, path, MAX_PATH))
        log_line("dxgi.dll %s\n", log_path(path, text, sizeof text));
    if (GetEnvironmentVariableW(L"THIEF_MOUSEFIX_DXGI", path, MAX_PATH) - 1 < MAX_PATH - 1) /* set by dxgi.dll */
        log_line("dxgi.dll: %s\n", log_path(path, text, sizeof text));
    /* dxgi.dll could not start the mod and wrote why into this log, which open_log has begun anew since */
    if (GetEnvironmentVariableW(L"THIEF_MOUSEFIX_LOADER", path, MAX_PATH) - 1 < MAX_PATH - 1)
        log_line("dxgi.dll did not start the mod: %s\n", log_path(path, text, sizeof text));
}

/* The engine's IScriptModule: name plus script class iteration; this module has no classes. */
typedef struct ScriptModule ScriptModule;
struct ScriptModuleVtbl {
    HRESULT(STDMETHODCALLTYPE *QueryInterface)(ScriptModule *self, REFIID riid, void **out);
    ULONG(STDMETHODCALLTYPE *AddRef)(ScriptModule *self);
    ULONG(STDMETHODCALLTYPE *Release)(ScriptModule *self);
    const char *(STDMETHODCALLTYPE *GetName)(ScriptModule *self);
    const void *(STDMETHODCALLTYPE *GetFirstClass)(ScriptModule *self, void *iter);
    const void *(STDMETHODCALLTYPE *GetNextClass)(ScriptModule *self, void *iter);
    void(STDMETHODCALLTYPE *EndClassIter)(ScriptModule *self, void *iter);
};
struct ScriptModule {
    const struct ScriptModuleVtbl *vtbl;
};

static const GUID iid_unknown = {0x00000000, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID iid_script_module = {0xd40000d4, 0x7b54, 0x12a3, {0x83, 0x48, 0x00, 0xaa, 0x00, 0xa8, 0x2b, 0x51}};
static char module_name[256] = "thief_mousefix";

static HRESULT STDMETHODCALLTYPE sm_query(ScriptModule *self, REFIID riid, void **out)
{
    if (IsEqualGUID(riid, &iid_unknown) || IsEqualGUID(riid, &iid_script_module)) {
        *out = self;
        return S_OK;
    }
    *out = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE sm_ref(ScriptModule *self) { (void)self; return 1; } /* static object */
static const char *STDMETHODCALLTYPE sm_name(ScriptModule *self) { (void)self; return module_name; }
static const void *STDMETHODCALLTYPE sm_no_class(ScriptModule *self, void *iter) { (void)self; (void)iter; return NULL; }
static void STDMETHODCALLTYPE sm_end(ScriptModule *self, void *iter) { (void)self; (void)iter; }
static const struct ScriptModuleVtbl sm_vtbl = {sm_query, sm_ref, sm_ref, sm_name, sm_no_class, sm_no_class, sm_end};
static ScriptModule script_module = {&sm_vtbl};

static const char *start_status;

static BOOL CALLBACK start_once(INIT_ONCE *once, void *param, void **context)
{
    const char *started_by = param, *status;
    const char *dbg_path = getenv("THIEF_MOUSEFIX_DEBUG");
    LARGE_INTEGER freq;
    SYSTEMTIME date;
    HMODULE self;

    (void)once, (void)context;
    open_log();
    GetLocalTime(&date);
    log_line("thief_mousefix %s started by %s, %04u-%02u-%02u\n", MOUSEFIX_VERSION, started_by,
             (unsigned)date.wYear, (unsigned)date.wMonth, (unsigned)date.wDay);
    log_system();
    load_settings();
    QueryPerformanceFrequency(&freq);
    stale_ticks = freq.QuadPart * STALE_MS / 1000;
    idle_ticks = freq.QuadPart; /* 1 s */
    if (dbg_path && *dbg_path && (dbg = fopen(dbg_path, "w")))
        setvbuf(dbg, NULL, _IONBF, 0); /* the CRT has no line buffering; keep lines on a kill */
    /* Patched code calls into this DLL, so it must never unload. */
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                            (LPCWSTR)(void *)start_once, &self))
        status = "could not pin the module, nothing patched";
    else if (!(status = install()))
        status = "active";
    log_line("thief_mousefix %s: %s\n", MOUSEFIX_VERSION, status);
    log_line("gameplay options: %s\n", options_status ? options_status : "active");
    if (dbg)
        fprintf(dbg, "S %s %s\n", MOUSEFIX_VERSION, status);
    start_status = status;
    return TRUE;
}

/* Patches the game once (InitOnce: whichever entry point comes first, the other waits for it and gets
   the same status); returns "active" or why not. Both entry points run on the game's main thread, as
   every patched code site does (logged per site in a 3.3 test build; only SDL's raw input thread is
   another, and it reaches the module through an import slot swapped atomically): while the code is
   patched, the main thread is here, so no thread runs it half written. */
static const char *start(const char *started_by)
{
    static INIT_ONCE once = INIT_ONCE_STATIC_INIT;

    InitOnceExecuteOnce(&once, start_once, (void *)started_by, NULL);
    return start_status;
}

/* Called by the mod's dxgi.dll at the game's first SDL_InitSubSystem call: its main thread, at startup,
   before the window, renderer and input exist, outside the loader lock. */
__declspec(dllexport) void MousefixStart(void)
{
    start("dxgi.dll at game start");
}

__declspec(dllexport) BOOL ScriptModuleInit(const char *name, void *script_man, MPrintfFn mprintf, void *alloc,
                                            ScriptModule **out)
{
    static int logged;
    const char *status = start("the mod package at mission load");

    (void)script_man;
    (void)alloc;
    if (!out)
        return FALSE;
    log_line("mission loading: script module %s\n", name ? name : "(no name)");
    if (name && *name)
        lstrcpynA(module_name, name, sizeof module_name);
    if (!options_status && !scripts_told)
        tell_scripts();
    if (!logged && !options_status && !commands_set_up)
        log_line("gameplay options: the module started after the game set up input (no dxgi.dll start), "
                 "so the toggles, Block Cancels Bow, Thief 2 Speed Tiers, the zoom, detach and run keys and "
                 "Auto Bunny Hop are off, and the startup videos were not skipped\n");
    if (!logged && mprintf)
        mprintf(0xa, "thief_mousefix %s: %s\n", MOUSEFIX_VERSION, status);
    logged = 1;
    *out = &script_module;
    return TRUE;
}

__declspec(dllexport) BOOL ScriptModuleTerm(void)
{
    return TRUE; /* the module stays loaded (pinned) and patched */
}
