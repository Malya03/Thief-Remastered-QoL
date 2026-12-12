// SPDX-License-Identifier: MPL-2.0
// Self-check of the HUD script (mod/sq_scripts/thief_mousefix.nut) without the game: the loot, ghost and
// layout logic against stand-ins for the Dark script services it calls. Needs the Squirrel 3 interpreter.
// Run from the repository root: sq test/hud_test.nut

// The game's print ends each line; sq's does not.
local sqPrint = print;
::print <- function(text) { sqPrint(text + "\n"); };

// --- stand-ins for the game's services ---------------------------------------------------------------
cfg <- {};      // Dark config ints
quest <- {};    // quest vars
props <- {};    // obj -> {prop -> value, or {field -> value}}
arch <- {};     // archetype -> [objs]
links <- [];    // [kind, from, to, {field -> value}]
drawn <- [];    // [text, x, y] DrawString calls this frame
barLines <- []; // y of DrawLine calls this frame
itemsAt <- {};  // TOverlay item -> [x, y, w, h]
nextItem <- 0;

class int_ref { v = 0; function tointeger() { return v; } }
class vector { x = 0.0; y = 0.0; z = 0.0; }
class IDarkOverlayHandler {}

Engine <- {
	function ConfigIsDefined(name) { return name in ::cfg; }
	function ConfigGetInt(name, r) { r.v = ::cfg[name]; }
	function GetCanvasSize(w, h) { w.v = 640; h.v = 480; }
};
Object <- {
	function Named(name) { return name == "Player" ? 1 : 0; }
	function Exists(obj) { return obj in ::props; }
	function GetDescendants(a) { return a in ::arch ? ::arch[a] : []; }
};
Property <- {
	function Possessed(obj, p) { return obj in ::props && p in ::props[obj]; }
	function Get(obj, p, field = null) {
		if (!Possessed(obj, p))
			return 0;
		local v = ::props[obj][p];
		return field == null ? v : field in v ? v[field] : 0;
	}
};
Quest <- {
	function Exists(n) { return n in ::quest; }
	function Get(n) { return n in ::quest ? ::quest[n] : 0; }
	function Set(n, v) { ::quest[n] <- v; }
};
Link <- {
	function GetAll(kind, from, to) {
		local out = [];
		foreach (i, l in ::links)
			if (l[0] == kind && l[1] == from && (to == 0 || l[2] == to))
				out.append(i);
		return out;
	}
};
LinkTools <- { function LinkGetData(l, field) { return ::links[l][3][field]; } };
function sLink(l) { return {dest = ::links[l][2]}; }
Physics <- { function GetVelocity(obj, v) { v.x = 3.0; v.y = 4.0; } };
DarkUI <- { function GetHighlightObj() { return 0; } };
DarkOverlay <- {
	function AddHandler(h) {}
	function SetTextColor(r, g, b) {}
	function DrawString(t, x, y) { ::drawn.append([t, x, y]); }
	function DrawLine(x0, y0, x1, y1) { ::barLines.append(y0); }
	function GetStringSize(t, w, h) { w.v = 6 * t.len(); h.v = 10; }
	function CreateTOverlayItem(x, y, w, h, a, t) { ::itemsAt[::nextItem] <- [x, y, w, h]; return ::nextItem++; }
	function DestroyTOverlayItem(i) { delete ::itemsAt[i]; }
	function BeginTOverlayUpdate(i) { return true; }
	function EndTOverlayUpdate() {}
	function FillTOverlay(c, a) {}
	function UpdateTOverlaySize(i, w, h) { ::itemsAt[i][2] = w; ::itemsAt[i][3] = h; }
	function UpdateTOverlayPosition(i, x, y) { ::itemsAt[i][0] = x; ::itemsAt[i][1] = y; }
	function UpdateTOverlayAlpha(i, a) {}
	function DrawTOverlayItem(i) {}
	function GetBitmap(n) { return 1; }
	function DrawBitmap(b, x, y) {}
};

failures <- 0;
function check(ok, what) {
	if (!ok) {
		print("FAIL: " + what);
		::failures++;
	}
}
function shown(prefix) { // the drawn line starting with prefix, or null
	foreach (d in ::drawn)
		if (d[0].len() >= prefix.len() && d[0].slice(0, prefix.len()) == prefix)
			return d;
	return null;
}

dofile("mod/sq_scripts/thief_mousefix.nut");
hud <- ::g_mousefixHud;

// 15 frames: each of the script's every-15-frames jobs (settings, loot, alert) runs once.
function frames() {
	for (local i = 0; i < 15; i++) {
		::drawn = [];
		::barLines = [];
		hud.DrawHUD();
	}
}

// --- loot ---------------------------------------------------------------------------------------------
props[1] <- {};                                 // the player
props[10] <- {Loot = {Gold = 50}};              // lying around
props[11] <- {Loot = {Gems = 25}};
props[12] <- {Loot = {Art = 25}};               // carried
props[13] <- {Loot = {Gold = 7}};               // an archetype's Loot: not counted
arch["Object"] <- [10, 11, 12, -13];
links.append(["Contains", 1, 12, {}]);
cfg.mousefix_loot <- 1;
frames();
check(shown("Loot: 25 / 100") != null, "loot found / total");
check(quest.mousefix_loot_all == 100, "loot total kept in the quest var");
cfg.mousefix_loot = 3;
hud.frame = 0;
frames();
check(shown("Loot left: 75") != null, "loot remaining");
// A loot goal (visible): met at 50.
quest.goal_type_0 <- 3;
quest.goal_loot_0 <- 50;
quest.total_loot <- 50;
hud.frame = 0;
hud.lootGoal = -1;
frames();
check(shown("Loot left: 50   Goal met") != null, "loot goal met");
// Found past the total (loot made after the first count): recounted, never under found.
quest.total_loot = 130;
frames();
check(hud.lootAll == 130 && quest.mousefix_loot_all == 130, "loot total recounted to found");
check(shown("Loot left: 0") != null, "nothing left once found passes the total");

// --- ghost / alert --------------------------------------------------------------------------------------
props[20] <- {AI = 1, AI_Team = 2, AI_Alertness = {Level = 1}}; // a guard (Bad 1)
props[21] <- {AI = 1, AI_Team = 1, AI_Alertness = {Level = 3}}; // a rat (Neutral)
props[22] <- {AI = 1, AI_Team = 2, AI_Mode = 5, AI_Alertness = {Level = 3}}; // a dead guard
props[23] <- {AI = 1, AI_Team = 3, AI_Alertness = {Level = 3}}; // a guard fighting the rat
props[24] <- {AI = 1, AI_Team = 2, AI_Alertness = {Level = 0}}; // an old link: the AI is calm
arch["Creature"] <- [20, 21, 22, 23, 24];
links.append(["AIAwareness", 20, 1, {Level = 1}]);
links.append(["AIAwareness", 21, 1, {Level = 3}]); // the rat: not hostile
links.append(["AIAwareness", 22, 1, {Level = 3}]); // dead
links.append(["AIAwareness", 23, 21, {Level = 3}]); // aware of the rat, not the player
links.append(["AIAwareness", 23, 1, {Level = 1}]);  // and of the player only a little
links.append(["AIAwareness", 24, 1, {Level = 3}]);  // a level left from long ago
cfg.mousefix_ghost <- 0;                        // off: tracked anyway
hud.ais = null;                                 // as at the next AI scan
frames();
check(hud.alertLevel == 1 && hud.alertPeak == 1, "alert tracked with the readout off, hostile only");
cfg.mousefix_ghost = 1;
hud.frame = 0;
frames();
check(shown("GHOST   Alert: Low") != null, "ghost while low");
guardLink <- 1; // links[1]: the guard's (links[0] is the Contains)
links[guardLink][3].Level = 2;
frames();
check(shown("GHOST   Alert: Low") != null, "the link alone is not enough: alertness 1");
props[20].AI_Alertness.Level = 2;
frames();
check(shown("ALERTED   Alert: Moderate") != null, "alerted at moderate");
links[guardLink][3].Level = 0;
frames();
check(shown("ALERTED   Alert: Low") != null && quest.mousefix_ghost_peak == 2, "peak kept"); // guard 23: Low
// A new script (a loaded save) starts from the quest var.
hud.alertPeak = -1;
hud.ais = null;
frames();
check(shown("ALERTED") != null, "peak from the quest var");

// --- layout -----------------------------------------------------------------------------------------------
ND <- {g_PlayerCore = {m_handlers = [], function Subscribe(h, m) {}}}; // thiefee: the bow bar and scaled HUD need it
cfg.mousefix_ghost = 0;
cfg.mousefix_loot = 0;
cfg.mousefix_speed <- 1;
cfg.mousefix_bow_draw <- 1;
cfg.mousefix_bow_draw_state <- 2;
cfg.mousefix_bow_draw_pct <- 50;
hud.frame = 0;
frames();
local s = shown("5.0");
check(s != null && s[2] == 240 + 40, "speed under the crosshair");
check(barLines.len() && barLines[0] == 240 + 18, "bow bar under the stock crosshair");
// A big custom crosshair: the speed readout moves under the bow bar.
cfg.reticule_enabled <- 1;
cfg.mousefix_crosshair <- 2;
cfg.mousefix_ch_size <- 20;
cfg.mousefix_ch_gap <- 10;
hud.frame = 0;
frames();
s = shown("5.0");
check(barLines.len() && barLines[0] == 240 + 42, "bow bar under a big crosshair");
check(s != null && s[2] >= barLines[0] + 6, "speed clear of the bow bar");
// Corners: right edges at the margin, bottom rows above the health row.
cfg.mousefix_hud_pos <- 4;
cfg.mousefix_loot = 2;
hud.frame = 0;
frames();
s = shown("5.0");
local l = shown("Loot: ");
check(s != null && s[1] + 6 * 3 == 640 - 12 && l != null && l[2] == s[2] + 12 && l[2] + 12 == 480 - 40,
	"bottom right corner");
// HUD Scale 200%: one item, kept on screen.
cfg.mousefix_hud_scale <- 200;
hud.frame = 0;
frames();
hud.DrawTOverlay();
check(hud.hudItems != null && hud.hudItems.len() == 1, "one scaled block");
local it = itemsAt[hud.hudItems[0][0]];
check(it[0] >= 0 && it[0] + it[2] <= 640 + 8 * 2 && it[1] + it[3] == 480 - 40, "scaled block on screen");
hud.OnEndScript(null);
check(hud.hudItems == null, "scaled items freed at the end");

if (failures)
	throw failures + " HUD check(s) failed";
print("hud checks passed");
