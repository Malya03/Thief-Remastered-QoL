// SPDX-License-Identifier: MPL-2.0
// Self-check of the HUD script (mod/sq_scripts/thief_mousefix.nut) without the game: the loot, ghost and
// layout logic, and that one failing readout leaves the rest, against stand-ins for the Dark script services
// it calls. Needs the Squirrel 3 interpreter.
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
bitmapsAt <- []; // y of DrawBitmap calls
itemsAt <- {};  // TOverlay item -> [x, y, w, h]
nextItem <- 0;
scans <- 0;     // GetDescendants("Object") calls: loot counts of the whole map

class int_ref { v = 0; function tointeger() { return v; } }
class string { v = ""; function _tostring() { return v; } }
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
	function GetDescendants(a) { if (a == "Object") ::scans++; return a in ::arch ? ::arch[a] : []; }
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
fmName <- "";
Version <- { function GetCurrentFM(s) { s.v = ::fmName; } };
DarkGame <- { function GetCurrentMission() { return 2; } };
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
	function DrawBitmap(b, x, y) { ::bitmapsAt.append(y); }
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
quest.goal_visible_0 <- 1;
quest.goal_loot_0 <- 50;
quest.total_loot <- 50;
hud.frame = 0;
hud.lootGoal = null;
frames();
check(shown("Loot left: 50   Goal met") != null, "loot goal met");
// Found past the total (loot made after the first count): recounted, never under found.
quest.total_loot = 130;
frames();
check(hud.lootAll == 130 && quest.mousefix_loot_all == 130, "loot total recounted to found");
check(shown("Loot left: 0") != null, "nothing left once found passes the total");
// All of it found, then loot made by a script: counted again within 300 frames, not on every frame.
props[14] <- {Loot = {Gold = 50}};
arch["Object"].append(14);
local scansWere = scans;
hud.frame = 10;
frames();
check(scans == scansWere && hud.lootAll == 130 && shown("Loot left: 0") != null, "no map scan each frame at 100%");
hud.frame = 300;
frames();
check(scans == scansWere + 1 && hud.lootAll == 150 && shown("Loot left: 20") != null, "loot made later, found at 100%");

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
// An AI with no alertness to read, and a link with no level: skipped, and the scan goes on to the rest.
props[25] <- {AI = 1, AI_Team = 2, AI_Alertness = {Level = null}};
arch["Creature"].insert(0, 25);
links.append(["AIAwareness", 25, 1, {Level = 3}]);
links.append(["AIAwareness", 20, 1, {Level = null}]);
links[guardLink][3].Level = 3;
props[20].AI_Alertness.Level = 3;
hud.ais = null;
frames();
check(hud.alertLevel == 3 && !(hud.failed != null && "TrackAlert" in hud.failed), "null alertness and link level skipped");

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

// A readout that throws: logged once, and the other readouts and the bow bar still drawn.
cfg.mousefix_hud_scale = 100;
cfg.mousefix_hud_pos = 0;
local velocity = Physics.GetVelocity;
Physics.GetVelocity = function(obj, v) { throw "no physics"; };
hud.frame = 0;
frames();
check(shown("5.0") == null && shown("Loot: ") != null && barLines.len() && "Speed" in hud.failed,
	"one readout failing leaves the rest");
Physics.GetVelocity = velocity;
cfg.mousefix_speed = 0;

// A goal of all loot and of gold (VictoryCheck checks each): met only once the gold is found too; loot on a
// body the player carries is not found yet, as in the game's own sum.
cfg.mousefix_loot = 3;
quest.goal_gold_0 <- 60;
hud.lootGoal = null;
hud.frame = 0;
frames();
check(shown("Loot left: 20   Goal: 60") != null, "gold goal not met by other loot");
links.append(["Contains", 1, 10, {}]);  // 50 gold carried
props[30] <- {};                        // a carried body, with 50 gold on it
links.append(["Contains", 1, 30, {}]);
links.append(["Contains", 30, 14, {}]);
hud.frame = 0;
frames();
check(hud.lootBy[1] == 50 && hud.lootBy[0] == 75, "loot on a carried body not counted");
check(shown("Loot left: 20   Goal: 60") != null, "gold goal not met by it");
links.append(["Contains", 1, 14, {}]);  // taken off the body
hud.frame = 0;
frames();
check(hud.lootBy[1] == 100 && shown("Loot left: 20   Goal met") != null, "gold goal met");

// Goals: the original missions' own (no goal_type), and only those of this difficulty even if made visible.
quest.goal_type_0 = 0;
quest.difficulty <- 2;
quest.goal_visible_2 <- 0; // Lord Bafford's Manor on Expert: 350 is for Hard
quest.goal_visible_4 <- 1;
check(hud.Goal()[0] == 700, "loot goal of an original mission");
fmName = "somefm";
check(hud.Goal()[0] == 0, "not in a fan mission");
fmName = "";
quest.goal_visible_4 = 0;
foreach (n, v in {goal_type_6 = 3, goal_visible_6 = 1, goal_loot_6 = 700, goal_max_diff_6 = 0,
	goal_type_7 = 3, goal_visible_7 = 1, goal_loot_7 = 1500, goal_min_diff_7 = 1, goal_max_diff_7 = 1,
	goal_type_8 = 3, goal_visible_8 = 1, goal_loot_8 = 2000, goal_min_diff_8 = 2})
	quest[n] <- v;
foreach (d, want in [700, 1500, 2000]) {
	quest.difficulty = d;
	check(hud.Goal()[0] == want, "loot goal of difficulty " + d);
}

// A long bracket: its bars are drawn whole, from more than one of the 32 units high bitmaps.
cfg.mousefix_crosshair = 8;
cfg.mousefix_ch_thickness <- 2;
hud.frame = 0;
frames();
bitmapsAt = [];
hud.DrawTOverlay();
check(bitmapsAt.find(32) != null, "long crosshair bars drawn whole");

if (failures)
	throw failures + " HUD check(s) failed";
print("hud checks passed");
