// SPDX-License-Identifier: MPL-2.0
// thief_mousefix HUD: a custom crosshair, a speed readout, toggle indicators and a loot count, set in
// Options > Controls > Mod Settings.
// The mod's DLL hands the settings over as Dark config ints (mousefix_*); without them nothing is drawn.
// The crosshair replaces thiefee's (Remastered Graphics) and follows the game's Reticle option; on what
// can be used (DarkUI.GetHighlightObj) it takes the highlight color and may grow, as set. The text
// readouts need neither.
//
// Sizes are HUD units: the canvas is 480 units high (2.25 px at 1080p, 3 px at 1440p). DrawLine takes
// whole units and draws 1 px lines; thick bars and dots are TOverlay items of their own (see DrawTOverlay).

class MousefixHud extends IDarkOverlayHandler
{
	// No constructor: one would skip the native base constructor, and AddHandler would ignore the handler.
	frame = 0;
	style = 0; // 0 thiefee's, 1 dot, 2 cross, 3 cross + dot, 4 circle, 5 circle + dot, 6 T, 7 T + dot, 8 brackets
	size = 4; // length
	gap = 2;
	thick = 0; // 0: 1 px lines
	dot = 0; // 0: as thick as the lines
	outline = 0; // units of black around it
	opacity = 100;
	color = 1; // an index into RGB, idle
	hlColor = 0; // on what can be used
	hl = 1; // on what can be used: 0 no change, 1 color, 2 color and 2 units more gap
	static RGB = [[255, 255, 255], [150, 150, 150], [60, 255, 60], [0, 220, 255], [255, 230, 0], [255, 40, 40],
		[255, 0, 255], [255, 140, 0]]; // as color_rgb in mousefix.c and intrface/mousefix_c<i>.png
	speed = 0; // 0 off, 1 horizontal, 2 3D
	toggles = 0; // Toggle Indicators
	loot = 0; // Loot Tracker
	lootAll = -1; // loot in the mission, once counted
	lootGot = 0; // loot found, counted every 15 frames
	custom = false; // a custom crosshair is on screen
	stockHidden = false;
	items = null; // the crosshair's TOverlay items, [handle, x, y, kind] (0 lines, 1 bar, 2 outline bar)
	itemsFor = "";
	itemsAlpha = -1;
	itemsColor = null; // the color last drawn into them
	lines = null; // 1 px lines [x0, y0, x1, y1] of the crosshair and (olines) of its outline, for the lines item
	olines = null;
	bitmaps = null; // solid 32 x 32 unit bitmaps, intrface/mousefix_c<i>.png per color, then mousefix_black
	subscribed = false; // to thiefee's EndScript, see OnEndScript
	reticle = null; // thiefee's ReticuleHandler, once found
	failed = null;

	function Fail(what, e)
	{
		if (failed == null)
			failed = {};
		if (!(what in failed)) {
			failed[what] <- true;
			print("thief_mousefix HUD: " + what + ": " + e);
		}
	}

	function Config(name, def)
	{
		if (!Engine.ConfigIsDefined(name))
			return def;
		local v = int_ref();
		Engine.ConfigGetInt(name, v);
		return v.tointeger();
	}

	// Defaults as in the settings table of mousefix.c, which hands these over (keep both the same).
	function Refresh()
	{
		if (frame++ % 15)
			return; // settings change in menus only, and OnUIEnterMode reads them at once
		style = Config("mousefix_crosshair", 0);
		size = Config("mousefix_ch_size", 4);
		gap = Config("mousefix_ch_gap", 2);
		thick = Config("mousefix_ch_thickness", 0);
		opacity = Config("mousefix_ch_opacity", 100);
		dot = Config("mousefix_ch_dot", 0);
		outline = Config("mousefix_ch_outline", 0);
		color = Config("mousefix_ch_color", 1);
		hlColor = Config("mousefix_ch_hl_color", 0);
		hl = Config("mousefix_ch_hl", 1);
		speed = Config("mousefix_speed", 0);
		toggles = Config("mousefix_toggles", 0);
		loot = Config("mousefix_loot", 0);
		custom = style > 0 && ("ND" in getroottable()) && Config("reticule_enabled", 0) == 1;
	}

	// Hides thiefee's reticle while a custom one is on, and gives it back its Reticle option after.
	// thiefee sets m_reticuleEnabled only when the option changes, so setting it each frame holds.
	function StockReticle(show)
	{
		if (reticle == null) {
			if (!("ND" in getroottable()) || !("g_PlayerCore" in ND))
				return;
			foreach (h in ND.g_PlayerCore.m_handlers)
				if (("m_name" in h) && h.m_name == "ReticuleHandler")
					reticle = h;
			if (reticle == null)
				return;
		}
		if (!show) {
			reticle.m_reticuleEnabled = 0;
			stockHidden = true;
		} else if (stockHidden) {
			reticle.m_reticuleEnabled = Config("reticule_enabled", 0) == 1 ? 1 : 0;
			stockHidden = false;
		}
	}

	function Canvas()
	{
		local w = int_ref(), h = int_ref();
		Engine.GetCanvasSize(w, h);
		return [w.tointeger(), h.tointeger()];
	}

	// Bright on what can be used, as thiefee's reticle.
	function Bright()
	{
		try {
			return Object.Exists(DarkUI.GetHighlightObj()) ? true : false;
		} catch (e) {
			Fail("highlight", e);
		}
		return false;
	}

	// A horizontal (y0 == y1) or vertical bar into the shape sh: a 1 px line, or t units thick (below / right).
	function Bar(sh, t, x0, y0, x1, y1)
	{
		if (t <= 0)
			sh.lines.append([x0, y0, x1, y1]);
		else if (y0 == y1)
			sh.rects.append([x0, y0, x1 - x0, t]);
		else
			sh.rects.append([x0, y0, t, y1 - y0]);
	}

	// A 1 px circle as lines, into list.
	function Circle(list, cx, cy, r)
	{
		local n = 8 + 2 * r, px = cx + r, py = cy;
		for (local i = 1; i <= n; i++) {
			local a = 6.2831853 * i / n;
			local x = cx + floor(r * cos(a) + 0.5).tointeger(), y = cy + floor(r * sin(a) + 0.5).tointeger();
			list.append([px, py, x, y]);
			px = x;
			py = y;
		}
	}

	// The crosshair centered on (cx, cy), grow units more gap: bars [x, y, w, h], 1 px lines, 1 px circles
	// (radius) and the outline's bars and circles, as mousefix.shape in the menu Lua of mousefix.c draws its
	// preview (keep the two the same). A thick one lies around the block (cx, cy) - (cx + thick, cy + thick),
	// moved up-left by half of it; with whole units an odd thickness lies half a unit off.
	function Shape(cx, cy, grow)
	{
		local sh = {rects = [], lines = [], rings = [], orects = [], orings = []};
		local s = size, g = gap + grow, t = thick, o = outline, d = dot > 0 ? dot : (thick > 0 ? thick : 1);
		local mx = cx - t / 2, my = cy - t / 2;
		if (style == 2 || style == 3 || style == 6 || style == 7) {
			Bar(sh, t, mx + t + g, my, mx + t + g + s, my);
			Bar(sh, t, mx - g - s, my, mx - g, my);
			Bar(sh, t, mx, my + t + g, mx, my + t + g + s);
			if (style == 2 || style == 3)
				Bar(sh, t, mx, my - g - s, mx, my - g);
		} else if (style == 4 || style == 5) {
			sh.rings.append(s + grow);
		} else if (style == 8) {
			local l = s / 3 > 1 ? s / 3 : 1;
			Bar(sh, t, cx - g - t, cy - s, cx - g - t, cy + s + t);
			Bar(sh, t, cx - g - t, cy - s, cx - g + l, cy - s);
			Bar(sh, t, cx - g - t, cy + s, cx - g + l, cy + s);
			Bar(sh, t, cx + g, cy - s, cx + g, cy + s + t);
			Bar(sh, t, cx + g - l, cy - s, cx + g + t, cy - s);
			Bar(sh, t, cx + g - l, cy + s, cx + g + t, cy + s);
		}
		if (style == 1 || style == 3 || style == 5 || style == 7)
			sh.rects.append([cx - d / 2, cy - d / 2, d, d]);
		if (o > 0) {
			foreach (q in sh.rects)
				sh.orects.append([q[0] - o, q[1] - o, q[2] + 2 * o, q[3] + 2 * o]);
			foreach (q in sh.lines) {
				local x = q[0] < q[2] ? q[0] : q[2], y = q[1] < q[3] ? q[1] : q[3];
				sh.orects.append([x - o, y - o, abs(q[2] - q[0]) + 2 * o + 1, abs(q[3] - q[1]) + 2 * o + 1]);
			}
			foreach (r in sh.rings)
				for (local j = 1; j <= o; j++) {
					if (r - j > 0)
						sh.orings.append(r - j);
					sh.orings.append(r + j);
				}
		}
		return sh;
	}

	function Speed(cx, cy)
	{
		local player = Object.Named("Player"), v = vector();
		if (!player)
			return;
		Physics.GetVelocity(player, v);
		local text = format("%.1f", speed == 2 ? sqrt(v.x * v.x + v.y * v.y + v.z * v.z) : sqrt(v.x * v.x + v.y * v.y));
		local w = int_ref(), h = int_ref();
		DarkOverlay.GetStringSize(text, w, h);
		DarkOverlay.SetTextColor(255, 255, 255);
		DarkOverlay.DrawString(text, cx - w.tointeger() / 2, cy + 40);
	}

	// What the toggles of the mod's DLL hold now (mousefix_toggle_state, set as it changes), under the speed.
	function Toggles(cx, cy)
	{
		local s = Config("mousefix_toggle_state", 0), text = "";
		foreach (i, name in ["CREEP", "LEAN L", "LEAN R", "LEAN F", "BLOCK", "BOW AIM"])
			if (s & (1 << i))
				text += (text == "" ? "" : "   ") + name;
		if (text == "")
			return;
		local w = int_ref(), h = int_ref();
		DarkOverlay.GetStringSize(text, w, h);
		DarkOverlay.SetTextColor(255, 220, 120);
		DarkOverlay.DrawString(text, cx - w.tointeger() / 2, cy + 52);
	}

	// Loot found (quest variable total_loot, the value the game counts) of all in the mission: the found plus
	// what is still lying around (objects with the Loot property), summed once per mission, at the first
	// draw. The game keeps no total of its own while playing.
	function Value(obj)
	{
		return Property.Get(obj, "Loot", "Gold") + Property.Get(obj, "Loot", "Gems") + Property.Get(obj, "Loot", "Art");
	}

	// Loot the player carries: picked-up loot stays an object in the inventory (Contains links from the
	// player), and the total_loot quest var is not kept up to date while playing (seen on File 1).
	function Carried()
	{
		local got = 0, player = Object.Named("Player");
		if (player)
			foreach (l in Link.GetAll("Contains", player, 0)) {
				local obj = sLink(l).dest;
				if (Property.Possessed(obj, "Loot"))
					got += Value(obj);
			}
		return got;
	}

	// The mission's loot, carried or not, counted the first time and kept in a mission quest var, which
	// the game saves with the game: a loaded save shows the same total.
	function Loot(right)
	{
		if (lootAll < 0 || frame % 15 == 1) {
			lootGot = Carried();
			local q = Quest.Get("total_loot");
			if (q > lootGot)
				lootGot = q;
		}
		if (lootAll < 0) {
			if (Quest.Exists("mousefix_loot_all"))
				lootAll = Quest.Get("mousefix_loot_all");
			else {
				lootAll = 0;
				foreach (obj in Object.GetDescendants("Object"))
					if (obj > 0 && Property.Possessed(obj, "Loot"))
						lootAll += Value(obj);
				Quest.Set("mousefix_loot_all", lootAll);
			}
			print("thief_mousefix HUD: loot " + lootGot + " found of " + lootAll);
		}
		local got = lootGot;
		local text = format("Loot: %d / %d", got, lootAll), w = int_ref(), h = int_ref();
		DarkOverlay.GetStringSize(text, w, h);
		DarkOverlay.SetTextColor(255, 255, 255);
		DarkOverlay.DrawString(text, right - w.tointeger() - 12, 12);
	}

	function DrawHUD()
	{
		try {
			Refresh();
			local c = Canvas();
			if (speed > 0)
				Speed(c[0] / 2, c[1] / 2);
			if (toggles)
				Toggles(c[0] / 2, c[1] / 2);
			if (loot)
				Loot(c[0]);
			StockReticle(!custom);
		} catch (e) {
			Fail("DrawHUD", e);
		}
	}

	function Drop()
	{
		if (items != null)
			foreach (it in items)
				DarkOverlay.DestroyTOverlayItem(it[0]);
		items = null;
		itemsFor = "";
	}

	function Add(x, y, w, h, alpha, kind)
	{
		local i = DarkOverlay.CreateTOverlayItem(x, y, w, h, alpha, true);
		if (i >= 0)
			items.append([i, x, y, kind]);
	}

	// Returns whether every item took it. Draws the crosshair into its items in color c: the lines item
	// gets the outline's circles in black, then the lines and circles; a bar's item gets a whole solid
	// bitmap of it, clipped, under a white text color in case that tints bitmaps. Contents stay, so this is
	// done again only for another color, over the same pixels: no clearing needed.
	function Paint(c)
	{
		if (bitmaps == null) {
			bitmaps = [];
			for (local i = 0; i < RGB.len(); i++)
				bitmaps.append(DarkOverlay.GetBitmap("mousefix_c" + i));
			bitmaps.append(DarkOverlay.GetBitmap("mousefix_black"));
		}
		local ok = true;
		foreach (it in items) {
			if (!DarkOverlay.BeginTOverlayUpdate(it[0])) {
				Fail("BeginTOverlayUpdate", "item " + it[0]);
				ok = false;
				continue;
			}
			if (it[3] == 0) {
				DarkOverlay.SetTextColor(0, 0, 0);
				foreach (l in olines)
					DarkOverlay.DrawLine(l[0] - it[1], l[1] - it[2], l[2] - it[1], l[3] - it[2]);
				DarkOverlay.SetTextColor(RGB[c][0], RGB[c][1], RGB[c][2]);
				foreach (l in lines)
					DarkOverlay.DrawLine(l[0] - it[1], l[1] - it[2], l[2] - it[1], l[3] - it[2]);
			} else {
				local b = bitmaps[it[3] == 2 ? RGB.len() : c];
				if (b < 0)
					Fail("bitmap", "intrface/mousefix_" + (it[3] == 2 ? "black" : "c" + c) + ".png not loaded");
				else {
					DarkOverlay.SetTextColor(255, 255, 255);
					DarkOverlay.DrawBitmap(b, 0, 0);
				}
			}
			DarkOverlay.EndTOverlayUpdate();
		}
		return ok;
	}

	// Called on entering game mode (a mission start, back from a menu). After a menu the TOverlay items show
	// nothing, even drawn into again (seen live), so the next DrawTOverlay makes them anew.
	function OnUIEnterMode()
	{
		itemsFor = "";
		frame = 0; // and settings from the menu are read at the next draw
	}

	// TOverlay items outlive the script, which ends with the mission (thiefee frees its bitmaps the same way).
	function OnEndScript(message)
	{
		Drop();
	}

	// The crosshair is TOverlay items, which have an alpha for its opacity and an exact size: one holds the
	// lines, one each bar (outline bars first, under the rest). (DrawSubBitmap would not do: it rounds its
	// source rectangle through screen pixels, so at 1080p a 3 unit wide one comes out 2 units, a 1 unit one
	// not at all.)
	function DrawTOverlay()
	{
		try {
			if (!custom) {
				Drop();
				return;
			}
			if (!subscribed && ("g_PlayerCore" in ND)) { // here: this script may load before thiefee's
				ND.g_PlayerCore.Subscribe(this, "EndScript");
				subscribed = true;
			}
			if (!subscribed)
				return; // items made now could not be freed at the mission's end
			local c = Canvas(), alpha = opacity * 255 / 100, bright = Bright();
			local grow = bright && hl == 2 ? 2 : 0, col = bright && hl > 0 ? hlColor : color;
			local key = format("%d %d %d %d %d %d %d %d %d", style, size, gap, thick, dot, outline, grow, c[0], c[1]);
			if (key != itemsFor) {
				Drop();
				local cx = c[0] / 2, cy = c[1] / 2, r = size + gap + grow + 2 * thick + outline + 4;
				local sh = Shape(cx, cy, grow);
				lines = sh.lines;
				olines = [];
				foreach (q in sh.rings)
					Circle(lines, cx, cy, q);
				foreach (q in sh.orings)
					Circle(olines, cx, cy, q);
				items = [];
				foreach (q in sh.orects)
					Add(q[0], q[1], q[2], q[3], alpha, 2);
				if (lines.len())
					Add(cx - r, cy - r, 2 * r + 1, 2 * r + 1, alpha, 0);
				foreach (q in sh.rects)
					Add(q[0], q[1], q[2], q[3], alpha, 1);
				itemsFor = key;
				itemsAlpha = alpha;
				itemsColor = null;
			}
			if (alpha != itemsAlpha) {
				foreach (it in items)
					DarkOverlay.UpdateTOverlayAlpha(it[0], alpha);
				itemsAlpha = alpha;
			}
			if (col >= 0 && col < RGB.len() && col != itemsColor && Paint(col))
				itemsColor = col; // else painted again next frame
			foreach (it in items)
				DarkOverlay.DrawTOverlayItem(it[0]);
		} catch (e) {
			Fail("DrawTOverlay", e);
		}
	}
}

::g_mousefixHud <- MousefixHud();
DarkOverlay.AddHandler(::g_mousefixHud);
print("thief_mousefix HUD: handler added");
