// SPDX-License-Identifier: MPL-2.0
// thief_mousefix HUD: a custom crosshair with a bow draw bar, a speed readout, toggle indicators, a loot
// count and a ghost / alert readout, set in Options > Controls > Mod Settings.
// The mod's DLL hands the settings over as Dark config ints (mousefix_*); without them nothing is drawn.
// The crosshair replaces thiefee's (Remastered Graphics) and follows the game's Reticle option; on what
// can be used (DarkUI.GetHighlightObj) it takes the highlight color and may grow, as set. The text
// readouts need neither.
//
// Sizes are HUD units: the canvas is 480 units high (2.25 px at 1080p, 3 px at 1440p). DrawLine takes
// whole units and draws 1 px lines; thick bars and dots are TOverlay items of their own (see DrawTOverlay).
// The text readouts are drawn straight at HUD Scale 100%; at another scale each block of them is drawn
// into a TOverlay item, which is shown at that size (UpdateTOverlaySize), so that needs thiefee too.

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
	loot = 0; // Loot Tracker: 0 off, 1 found / total, 2 found, 3 remaining
	lootAll = -1; // loot in the mission, once counted
	lootGot = 0; // loot found, counted every 15 frames
	lootBy = null; // loot found by kind, as Carried gives it: [all, gold, gems, goods]
	lootGoal = null; // what a visible loot goal asks for, as Goal gives it (all 0: none), read every 300 frames
	// What the loot goals of the original missions ask for, as Goal gives it, by goal number: their script
	// modules (miss02 to miss10-windows-x86_64.dll) check fixed amounts and set no goal_type.
	static GOALS = {
		[2] = {[2] = [350, 0, 0, 0], [4] = [700, 0, 0, 0]},
		[3] = {[5] = [500, 0, 0, 0], [6] = [1000, 0, 0, 0]},
		[4] = {[1] = [1000, 0, 0, 0], [3] = [2000, 0, 0, 0]},
		[5] = {[4] = [1000, 0, 0, 0], [5] = [1500, 0, 0, 0], [6] = [2000, 0, 0, 0]},
		[6] = {[1] = [1200, 0, 0, 0], [2] = [1500, 0, 0, 0], [5] = [500, 0, 0, 0]},
		[7] = {[3] = [750, 0, 0, 0], [4] = [1750, 0, 0, 0], [5] = [2000, 0, 0, 0]},
		[9] = {[1] = [1500, 0, 0, 0], [2] = [2000, 0, 500, 0]},
		[10] = {[2] = [1500, 0, 0, 0], [4] = [2400, 0, 0, 0]}
	};
	ghost = 0; // Ghost / Alert
	ais = null; // the mission's hostile AIs, found every 600 frames
	alertLevel = 0; // the highest awareness of the player a living hostile AI has now, 0 to 3
	alertPeak = -1; // the highest any AI reached this mission (kept in a quest var)
	bowDraw = 0; // Bow Draw Indicator
	hudPos = 0; // 0 default (speed and toggles under the crosshair, the rest top right), 1 to 4 corners
	hudScale = 100; // % of the text readouts
	blocks = null; // the text blocks this frame, for DrawTOverlay when scaled
	hudItems = null; // TOverlay items of the scaled blocks: [handle, w, h] per block
	custom = false; // a custom crosshair is on screen
	stockHidden = false;
	items = null; // the crosshair's TOverlay items, [handle, x, y, kind, w, h] (kind 0 lines, 1 bar, 2 outline bar)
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
		ghost = Config("mousefix_ghost", 0);
		bowDraw = Config("mousefix_bow_draw", 0);
		hudPos = Config("mousefix_hud_pos", 0);
		hudScale = Config("mousefix_hud_scale", 100);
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

	// A text line of a readout: [text, r, g, b], or null for none (DrawHUD adds its width).
	function Speed()
	{
		local player = Object.Named("Player"), v = vector();
		if (!player)
			return null;
		Physics.GetVelocity(player, v);
		local text = format("%.1f", speed == 2 ? sqrt(v.x * v.x + v.y * v.y + v.z * v.z) : sqrt(v.x * v.x + v.y * v.y));
		return [text, 255, 255, 255];
	}

	// What the toggles of the mod's DLL hold now (mousefix_toggle_state, set as it changes).
	function Toggles()
	{
		local s = Config("mousefix_toggle_state", 0), text = "";
		foreach (i, name in ["CREEP", "LEAN L", "LEAN R", "LEAN F", "BLOCK", "BOW AIM"])
			if (s & (1 << i))
				text += (text == "" ? "" : "   ") + name;
		return text == "" ? null : [text, 255, 220, 120];
	}

	// Loot found (quest variable total_loot, the value the game counts) of all in the mission: the found plus
	// what is still lying around (objects with the Loot property), summed once per mission, at the first
	// draw. The game keeps no total of its own while playing.
	function Value(obj)
	{
		return Property.Get(obj, "Loot", "Gold") + Property.Get(obj, "Loot", "Gems") + Property.Get(obj, "Loot", "Art");
	}

	// Loot the player carries, [all, gold, gems, goods]: picked-up loot stays an object in the inventory (a
	// Contains link from the player), and the game adds it to the total_loot quest var only at the
	// mission's end. As there, loot on a body over the shoulder counts once it is taken off it, and a
	// stack's StackCount does not matter: picking up more adds to the Loot of the one carried.
	function Carried()
	{
		local got = [0, 0, 0, 0], player = Object.Named("Player");
		if (!player)
			return got;
		foreach (l in Link.GetAll("Contains", player, 0)) {
			local item = sLink(l).dest;
			if (!Property.Possessed(item, "Loot"))
				continue;
			foreach (i, f in ["Gold", "Gems", "Art"]) {
				local v = Property.Get(item, "Loot", f);
				got[0] += v;
				got[i + 1] += v;
			}
		}
		return got;
	}

	// What a visible loot goal asks for, [all, gold, gems, goods], all 0 if none. Goals are quest vars
	// goal_<field>_<n>, n 0 to 31; the game's VictoryCheck (convict script module) takes goal_type 3 as loot
	// and checks goal_loot (all loot) and goal_gold, goal_gems, goal_goods each against what was found, so
	// "all" is the larger of goal_loot and the three together, and the goal is met when each is. Goals of the
	// original missions are in GOALS (not in a fan mission, whose number may be the same). As the game has
	// it, a goal counts when visible and for this difficulty: miss17 makes those of the others visible too.
	// Of several, the biggest.
	function Goal()
	{
		local goal = [0, 0, 0, 0], fm = string(), mission = DarkGame.GetCurrentMission(), diff = Quest.Get("difficulty");
		Version.GetCurrentFM(fm);
		local fixed = "" + fm == "" && mission in GOALS ? GOALS[mission] : {};
		for (local i = 0; i < 32; i++) {
			local n = "_" + i, typed = Quest.Exists("goal_type" + n);
			if (typed ? Quest.Get("goal_type" + n) != 3 : !(i in fixed))
				continue;
			if (!Quest.Get("goal_visible" + n)
				|| (Quest.Exists("goal_min_diff" + n) && diff < Quest.Get("goal_min_diff" + n))
				|| (Quest.Exists("goal_max_diff" + n) && diff > Quest.Get("goal_max_diff" + n)))
				continue;
			local need = typed ? [Quest.Get("goal_loot" + n), 0, 0, 0] : fixed[i], kinds = 0;
			if (typed)
				foreach (j, f in ["goal_gold", "goal_gems", "goal_goods"]) {
					need[j + 1] = Quest.Get(f + n);
					kinds += need[j + 1];
				}
			if (kinds > need[0])
				need[0] = kinds;
			if (need[0] > goal[0])
				goal = need;
		}
		return goal;
	}

	function CountLoot()
	{
		local all = 0;
		foreach (obj in Object.GetDescendants("Object"))
			if (obj > 0 && Property.Possessed(obj, "Loot"))
				all += Value(obj);
		return all;
	}

	// The mission's loot, carried or not, counted the first time and kept in a mission quest var, which
	// the game saves with the game: a loaded save shows the same total. Found past it, or all of it found
	// (loot made later, by a script, is not in the first count), it is counted again, never less than
	// found: found past it at once, found all of it every 300 frames, not a map scan each frame.
	function Loot()
	{
		if (lootAll < 0 || frame % 15 == 1) {
			lootBy = Carried();
			lootGot = lootBy[0];
			local q = Quest.Exists("total_loot") ? Quest.Get("total_loot") : 0;
			if (q > lootGot)
				lootGot = q;
		}
		if (lootAll < 0) {
			if (Quest.Exists("mousefix_loot_all"))
				lootAll = Quest.Get("mousefix_loot_all");
			else {
				lootAll = CountLoot();
				Quest.Set("mousefix_loot_all", lootAll);
			}
			print("thief_mousefix HUD: loot " + lootGot + " found of " + lootAll);
		}
		if (lootGot > lootAll || (lootGot == lootAll && frame % 300 == 7)) {
			local all = CountLoot();
			if (all < lootGot)
				all = lootGot;
			if (all != lootAll) {
				lootAll = all;
				Quest.Set("mousefix_loot_all", lootAll);
				print("thief_mousefix HUD: loot recounted, " + lootGot + " found of " + lootAll);
			}
		}
		if (lootGoal == null || frame % 300 == 2)
			lootGoal = Goal();
		local got = lootGot, goal = lootGoal[0], by = lootBy != null ? lootBy : [got, 0, 0, 0], text;
		local met = goal > 0 && got >= goal && by[1] >= lootGoal[1] && by[2] >= lootGoal[2] && by[3] >= lootGoal[3];
		if (loot == 3)
			text = format("Loot left: %d", lootAll > got ? lootAll - got : 0);
		else if (loot == 2)
			text = format("Loot: %d", got);
		else
			text = format("Loot: %d / %d", got, lootAll);
		if (goal > 0)
			text += met ? "   Goal met" : loot == 3 && goal > got ? format("   Goal: %d to go", goal - got) : format("   Goal: %d", goal);
		if (lootAll > 0 && got >= lootAll)
			return [text, 255, 200, 0]; // all of it
		if (met)
			return [text, 60, 255, 60];
		return [text, 255, 255, 255];
	}

	// Ghost / Alert: how alert living hostile AIs are about the player now (read 4 times a second), and how
	// far the mission has gone: GHOST while none got past Low, ALERTED once one reached Moderate, SPOTTED
	// once one reached High (the highest read, kept in a mission quest var: a loaded save keeps it). An AI
	// counts with the lower of its AI_Alertness Level and its AIAwareness link to the player: alertness
	// alone also rises for AI-vs-AI fights, and a link alone can hold an old level (seen on File 1: a
	// merchant at 3, alertness 0, no contact for minutes). Not AI_Alertness Peak: on File 1 an AI that
	// never saw the player starts with Peak 2. Hostile: AI_Team Bad 1 to 5, so rats and other neutral or
	// friendly AIs do not count. Tracked whether or not the readout is on, so turning it on mid-mission
	// shows what already happened.
	function TrackAlert()
	{
		if (ais == null || frame % 600 == 3) {
			ais = [];
			foreach (obj in Object.GetDescendants("Creature"))
				if (obj > 0 && Property.Possessed(obj, "AI") && Property.Get(obj, "AI_Team") >= 2)
					ais.append(obj);
		}
		if (alertPeak < 0)
			alertPeak = Quest.Exists("mousefix_ghost_peak") ? Quest.Get("mousefix_ghost_peak") : 0;
		if (frame % 15 != 4)
			return;
		local player = Object.Named("Player"), level = 0;
		if (!player)
			return;
		foreach (ai in ais) {
			if (!Object.Exists(ai))
				continue;
			if (Property.Possessed(ai, "AI_Mode") && Property.Get(ai, "AI_Mode") == 5)
				continue; // dead
			local alert = Property.Get(ai, "AI_Alertness", "Level");
			if (alert == null)
				continue; // no alertness to read (yet): null would throw at the compare, ending the scan
			foreach (l in Link.GetAll("AIAwareness", ai, player)) {
				local v = LinkTools.LinkGetData(l, "Level");
				if (v == null)
					continue;
				if (v > alert)
					v = alert;
				if (v > level)
					level = v;
			}
		}
		alertLevel = level;
		if (level > alertPeak) {
			alertPeak = level;
			Quest.Set("mousefix_ghost_peak", level);
		}
	}

	function Ghost()
	{
		local names = ["None", "Low", "Moderate", "High"], status = ["GHOST", "GHOST", "ALERTED", "SPOTTED"];
		local peak = alertPeak < 0 ? 0 : alertPeak > 3 ? 3 : alertPeak, level = alertLevel < 0 ? 0 : alertLevel > 3 ? 3 : alertLevel;
		local text = status[peak] + "   Alert: " + names[level];
		if (alertLevel >= 3 || alertPeak >= 3)
			return [text, 255, 60, 60];
		if (alertLevel >= 2 || alertPeak >= 2)
			return [text, 255, 200, 0];
		return [text, 60, 255, 60];
	}

	// Where the Bow Draw Indicator goes under the screen center: below the custom crosshair, or the
	// stock one (as size 4, gap 2).
	function BarOffset()
	{
		return 12 + (custom ? size + gap : 6);
	}

	// The Bow Draw Indicator: a bar under the crosshair, grey until a release would shoot, white, green fully
	// drawn (mousefix_bow_draw_pct and _state, set by the DLL as they change).
	function BowBar(cx, cy)
	{
		local state = Config("mousefix_bow_draw_state", 0);
		if (state == 0)
			return;
		local pct = Config("mousefix_bow_draw_pct", 0), x = cx - 12, y = cy + BarOffset();
		local c = state == 3 ? [60, 255, 60] : state == 2 ? [255, 255, 255] : [150, 150, 150];
		DarkOverlay.SetTextColor(40, 40, 40);
		DarkOverlay.DrawLine(x, y, x + 24, y);
		DarkOverlay.DrawLine(x, y + 1, x + 24, y + 1);
		DarkOverlay.SetTextColor(c[0], c[1], c[2]);
		local e = x + 24 * pct / 100;
		if (e > x) {
			DarkOverlay.DrawLine(x, y, e, y);
			DarkOverlay.DrawLine(x, y + 1, e, y + 1);
		}
	}

	// The readouts as blocks of lines, [x, y, align (0 left, 1 center, 2 right), from the bottom, lines]: by
	// default speed and toggles under the crosshair, the loot and ghost readouts top right (as 3.5); else all
	// in one corner. A null line keeps its row in the default layout and is left out in a corner.
	function Blocks(c)
	{
		local under = [speed > 0 ? Readout("Speed", Speed.bindenv(this)) : null,
			toggles ? Readout("Toggles", Toggles.bindenv(this)) : null];
		local side = [loot ? Readout("Loot", Loot.bindenv(this)) : null, ghost ? Readout("Ghost", Ghost.bindenv(this)) : null];
		if (hudPos == 0) {
			local y = bowDraw && BarOffset() + 6 > 40 ? BarOffset() + 6 : 40; // clear of the bow bar (2 high)
			return [[c[0] / 2, c[1] / 2 + y, 1, false, under], [c[0] - 12, 12, 2, false, side]];
		}
		local lines = [];
		foreach (part in [under, side])
			foreach (l in part)
				if (l != null)
					lines.append(l);
		local right = hudPos == 2 || hudPos == 4, bottom = hudPos >= 3;
		// Bottom corners clear the health row (about 27 canvas units high at 1440p, seen live); the weapon and
		// item icons, shown while one is selected, still can overlap.
		return [[right ? c[0] - 12 : 12, bottom ? c[1] - 40 : 12, right ? 2 : 0, bottom, lines]];
	}

	// A readout's line, or null if it throws (logged once): the other readouts still draw.
	function Readout(what, fn)
	{
		try {
			return fn();
		} catch (e) {
			Fail(what, e);
		}
		return null;
	}

	function Width(text)
	{
		local w = int_ref(), h = int_ref();
		DarkOverlay.GetStringSize(text, w, h);
		return w.tointeger();
	}

	// Draws a block's lines with their left edges at x0 (align 0), centers (1) or right edges (2) there.
	function DrawLines(lines, x0, y0, align)
	{
		foreach (i, l in lines) {
			if (l == null)
				continue;
			local w = l[4];
			DarkOverlay.SetTextColor(l[1], l[2], l[3]);
			DarkOverlay.DrawString(l[0], align == 0 ? x0 : align == 1 ? x0 - w / 2 : x0 - w, y0 + 12 * i);
		}
	}

	// Each part in a try of its own (and each readout, in Blocks): one that throws is logged once and leaves
	// the others drawn, the stock crosshair hidden or shown as it should be.
	function DrawHUD()
	{
		local c = null;
		try {
			Refresh();
		} catch (e) {
			Fail("Refresh", e);
		}
		try {
			TrackAlert();
		} catch (e) {
			Fail("TrackAlert", e);
		}
		try {
			c = Canvas();
			blocks = Blocks(c);
			foreach (b in blocks) // measured here: GetStringSize gives 0 in DrawTOverlay (seen live)
				foreach (l in b[4])
					if (l != null)
						l.append(Width(l[0]));
			if (hudScale == 100 || !subscribed) // scaled: DrawTOverlay draws them (subscribed: their items can be freed)
				foreach (b in blocks)
					DrawLines(b[4], b[0], b[3] ? b[1] - 12 * b[4].len() : b[1], b[2]);
		} catch (e) {
			blocks = null;
			Fail("DrawHUD", e);
		}
		try {
			if (c != null && bowDraw && ("ND" in getroottable()))
				BowBar(c[0] / 2, c[1] / 2);
		} catch (e) {
			Fail("BowBar", e);
		}
		try {
			StockReticle(!custom);
		} catch (e) {
			Fail("StockReticle", e);
		}
	}

	function DropHud()
	{
		if (hudItems != null)
			foreach (it in hudItems)
				if (it != null)
					DarkOverlay.DestroyTOverlayItem(it[0]);
		hudItems = null;
	}

	// HUD Scale other than 100%: each block goes into an item of its own (cleared and drawn anew each frame,
	// made anew when it needs more room), shown at the scale, placed so it stays on screen.
	function DrawHudItems()
	{
		local PAD = 8;
		if (hudScale == 100 || blocks == null) {
			DropHud();
			return;
		}
		if (hudItems == null || hudItems.len() != blocks.len()) {
			DropHud();
			hudItems = array(blocks.len(), null);
		}
		foreach (i, b in blocks) {
			local lines = b[4], w = 0;
			foreach (l in lines)
				if (l != null && l[4] > w)
					w = l[4];
			if (w == 0)
				continue;
			// Room on the right: the drawn text is a few pixels wider than GetStringSize says (seen live: the last
			// letter cut). In steps, so a changing number does not remake the item each frame.
			w = (w + 2 + PAD + 31) / 32 * 32;
			local h = 12 * lines.len() + 2, it = hudItems[i];
			if (it == null || it[1] < w || it[2] != h) {
				if (it != null)
					DarkOverlay.DestroyTOverlayItem(it[0]);
				local handle = DarkOverlay.CreateTOverlayItem(0, 0, w, h, 255, true);
				hudItems[i] = it = handle >= 0 ? [handle, w, h] : null;
				if (it == null) {
					Fail("CreateTOverlayItem", "HUD block " + i);
					continue;
				}
			}
			if (!DarkOverlay.BeginTOverlayUpdate(it[0])) {
				Fail("BeginTOverlayUpdate", "HUD block " + i);
				continue;
			}
			DarkOverlay.FillTOverlay(0, 0);
			DrawLines(lines, b[2] == 0 ? 2 : b[2] == 1 ? it[1] / 2 : it[1] - PAD, 1, b[2]);
			DarkOverlay.EndTOverlayUpdate();
			local sw = it[1] * hudScale / 100, sh = it[2] * hudScale / 100;
			local x = b[2] == 0 ? b[0] - 2 * hudScale / 100 : b[2] == 1 ? b[0] - sw / 2 : b[0] - sw + PAD * hudScale / 100;
			local y = b[3] ? b[1] - sh : b[1];
			DarkOverlay.UpdateTOverlaySize(it[0], sw, sh);
			DarkOverlay.UpdateTOverlayPosition(it[0], x, y);
			DarkOverlay.DrawTOverlayItem(it[0]);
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
			items.append([i, x, y, kind, w, h]);
	}

	// Returns whether every item took it. Draws the crosshair into its items in color c: the lines item
	// gets the outline's circles in black, then the lines and circles; a bar's item gets whole
	// solid bitmaps, clipped, under a white text color in case that tints bitmaps. Contents stay, so this is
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
					for (local y = 0; y < it[5]; y += 32) // a long bar takes several
						for (local x = 0; x < it[4]; x += 32)
							DarkOverlay.DrawBitmap(b, x, y);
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
		DropHud();
		frame = 0; // and settings from the menu are read at the next draw
	}

	// TOverlay items outlive the script, which ends with the mission (thiefee frees its bitmaps the same way).
	function OnEndScript(message)
	{
		Drop();
		DropHud();
	}

	function Subscribe()
	{
		if (!subscribed && ("ND" in getroottable()) && ("g_PlayerCore" in ND)) { // late: this script may load before thiefee's
			ND.g_PlayerCore.Subscribe(this, "EndScript");
			subscribed = true;
		}
	}

	// The crosshair is TOverlay items, which have an alpha for its opacity and an exact size: one holds the
	// lines, one each bar (outline bars first, under the rest). (DrawSubBitmap would not do: it rounds its
	// source rectangle through screen pixels, so at 1080p a 3 unit wide one comes out 2 units, a 1 unit one
	// not at all.)
	function DrawTOverlay()
	{
		try {
			Subscribe();
			if (subscribed)
				DrawHudItems();
		} catch (e) {
			Fail("DrawHudItems", e);
		}
		try {
			if (!custom) {
				Drop();
				return;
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
