/* SPDX-License-Identifier: MPL-2.0 */
/* Self-check of thief_mousefix: menu edits, Mod Settings page, settings file, turn scale, bow zoom and
   its sensitivity scaling, the bow draw state, command hooks (toggles, bow cancel, speed tiers, safe
   detach, a load, a mode made at the old address), the bunny hop, the input set-up, default keys, the key conflict warning and the
   startup video skips, against a fake game image. build.sh runs it where it can.
   Build: x86_64-w64-mingw32-gcc -I.. -o mftest.exe mftest.c
   Run in an empty folder, with the stock pages from the game's base.kpf (menu/options_controls.rml,
   menu/options_kbmbinds.rml): wine mftest.exe options_controls.rml out.rml options_kbmbinds.rml
   Then, in the same folder, check the page's key wrapper: lua page_keys.lua
   A fifth argument, the game's Thief1Remastered.exe, also checks the signatures against it. */
#include "mousefix.c"
#include <assert.h>

static char calls[1024];
static int ground, abort_calls, equipped = 1;
static BYTE mode[0x60];
static float cam[2] = {0, 1};
static int speed = 0x6000;
static void *bow_obj[1];
static char config_log[256];
static int quits;
static void fake_sdl_quit(void) { quits++; }

static void rec(const char *who, const char *val)
{
    snprintf(calls + strlen(calls), sizeof calls - strlen(calls), "%s:%s ", who, val);
}
#define EXPECT(text)                                                                                   \
    do {                                                                                               \
        if (strcmp(calls, text)) {                                                                     \
            printf("line %d: calls \"%s\", expected \"%s\"\n", __LINE__, calls, text);                 \
            exit(1);                                                                                   \
        }                                                                                              \
        calls[0] = 0;                                                                                  \
    } while (0)

static char *fake_block(char *n, char *v, int x) { (void)n, (void)x; rec("block", v); return NULL; }
static char *fake_use(char *n, char *v, int x) { (void)x; assert(!strcmp(n, "use_weapon")); rec("use", v); return NULL; }
static char *fake_jump(char *n, char *v, int x) { (void)n, (void)x; rec("jump", v); return NULL; }
static char *fake_lean(int i, char *v)
{
    static const char *names[] = {"left", "right", "forward"};
    rec(names[i], v);
    mode[0x4e] = atof(v) != 0; /* any release ends the lean, as the game's handlers do */
    return NULL;
}
static char *fake_lean0(char *n, char *v, int x) { (void)n, (void)x; return fake_lean(0, v); }
static char *fake_lean1(char *n, char *v, int x) { (void)n, (void)x; return fake_lean(1, v); }
static char *fake_lean2(char *n, char *v, int x) { (void)n, (void)x; return fake_lean(2, v); }
static char *fake_creep(char *n, char *v, int x)
{
    (void)n, (void)x;
    rec("creep", v);
    mode[0x4c] = AT(G_CREEP_HELD, int) = atof(v) != 0;
    return NULL;
}
static char *fake_forward(char *n, char *v, int x) { (void)n, (void)x; rec("fwd", v); return NULL; }
static char *fake_joy(char *n, char *v, int x) { assert(!strcmp(n, "joyforward")); (void)x; rec("joy", v); return NULL; }
static char *fake_runon(char *n, char *v, int x) { (void)n, (void)x; rec("run", v); return NULL; }
static void fake_climb_state(void) { rec("state", "-"); }
static void fake_make_mode(void) { rec("make", "-"); }
static void fake_climb_break(int obj, int push, int x)
{
    char v[32];
    snprintf(v, sizeof v, "%d,%d,%d", obj, push, x);
    rec("break", v);
}
static char *call(CmdFn hook, const char *val)
{
    char n[] = "cmd", v[8];
    strcpy(v, val);
    return hook(n, v, 0);
}
/* An input binder: a few keys (bound), and the bind, binddef and first key calls the module makes. */
static struct { char key[16], cmd[32], def[32]; } bound[8];
static int bound_index(const char *key)
{
    for (int i = 0; i < 8; i++)
        if (!bound[i].key[0] || !strcmp(bound[i].key, key))
            return strcpy(bound[i].key, key), i;
    assert(0);
    return 0;
}
static const char *fake_run(void *b, const char *line)
{
    char key[16], cmd[32];
    (void)b;
    if (sscanf(line, "binddef %15s %31s", key, cmd) == 2)
        strcpy(bound[bound_index(key)].def, cmd);
    else if (sscanf(line, "bind %15s %31s", key, cmd) == 2)
        strcpy(bound[bound_index(key)].cmd, cmd);
    else
        return assert(sscanf(line, "bind %15s", key) == 1), bound[bound_index(key)].cmd;
    return NULL;
}
static void fake_first_key(void *b, const char *cmd, char *out, int n)
{
    (void)b;
    *out = 0;
    for (int i = 0; i < 8; i++)
        if (!strcmp(bound[i].cmd, cmd))
            snprintf(out, n, "%s", bound[i].key);
}
static int context = 0;
static void fake_context_set(void *b, int c, int x) { (void)b, (void)x; context = c; }
static void fake_context_get(void *b, int *c) { (void)b; *c = context; }
static char shown[160]; /* the label a key binding row was drawn with */
static void fake_redraw(void *row) { strcpy(shown, ((MsvcString *)((BYTE *)row + ROW_LABEL))->u.ptr); }
static int fake_equipped(void *s) { (void)s; return equipped; }
static int fake_abort(void *s) { (void)s; abort_calls++; AT(G_BOW_ATTACK, int) = 0; return 1; }
static int fake_on_ground(int obj) { assert(obj == 5); return ground; }
static void fake_config_set(const char *name, int type, INT64 value)
{
    snprintf(config_log, sizeof config_log, "%s %d %lld", name, type, (long long)value);
}

static char *read_file(const char *path, long *n)
{
    FILE *in = fopen(path, "rb");
    char *data;
    assert(in);
    fseek(in, 0, SEEK_END);
    *n = ftell(in);
    rewind(in);
    data = malloc(*n);
    assert(fread(data, 1, *n, in) == (size_t)*n);
    fclose(in);
    return data;
}

static LONGLONG qpc_second(void)
{
    LARGE_INTEGER f;
    QueryPerformanceFrequency(&f);
    return f.QuadPart;
}

static int edit(const char *path, const char *out_path)
{
    long n;
    char *data = read_file(path, &n);
    MenuFile mf = {data, NULL, 0, n};
    int rows = edit_menu(&mf);
    if (out_path) {
        FILE *out = fopen(out_path, "wb");
        fwrite(mf.data, 1, (size_t)mf.len, out);
        fclose(out);
    }
    return rows;
}

static void press(char *(*hook)(char *, char *, int), const char *name, int down)
{
    char n[32], v[8];
    strcpy(n, name);
    strcpy(v, down ? "1.0" : "0");
    hook(n, v, 0);
}

/* Applies the exe's base relocations, which the mapping above leaves undone. */
static void relocate(BYTE *base)
{
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_DATA_DIRECTORY *d = &nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_BASERELOC];
    ULONGLONG delta = (ULONGLONG)base - nt->OptionalHeader.ImageBase;
    BYTE *p = base + d->VirtualAddress, *end = p + d->Size;
    DWORD old;

    if (!delta)
        return;
    assert(VirtualProtect(base, nt->OptionalHeader.SizeOfImage, PAGE_READWRITE, &old));
    while (p < end) {
        IMAGE_BASE_RELOCATION *b = (IMAGE_BASE_RELOCATION *)p;
        WORD *e = (WORD *)(b + 1);
        for (DWORD i = 0; i < (b->SizeOfBlock - sizeof *b) / 2; i++)
            if (e[i] >> 12 == IMAGE_REL_BASED_DIR64)
                *(ULONGLONG *)(base + b->VirtualAddress + (e[i] & 0xfff)) += delta;
        p += b->SizeOfBlock;
    }
}

/* Skip Intro Logos and Skip Intro Movie, at the code (or a copy of it) that checks for -skipmovies. */
static void check_skips(BYTE *logos, BYTE *intro)
{
    BYTE *nowhere = NULL; /* not mapped: VirtualProtect fails there */

    sig_at[SIG_SKIP_LOGOS] = logos, sig_at[SIG_SKIP_INTRO] = intro;
    SET(S_SKIP_LOGOS) = SET(S_SKIP_INTRO) = 0;
    skip_movies();
    assert(!memcmp(logos + MOVIE_JUMP, "\x74\x12", 2) && !memcmp(intro + MOVIE_JUMP, "\x75\x0c", 2));
    SET(S_SKIP_INTRO) = 1;
    skip_movies();
    assert(!memcmp(logos + MOVIE_JUMP, "\x74\x12", 2) && !memcmp(intro + MOVIE_JUMP, "\xeb\x0c", 2));
    SET(S_SKIP_LOGOS) = 1;
    sig_at[SIG_SKIP_INTRO] = nowhere; /* one that fails is logged and stops nothing */
    skip_movies();
    assert(!memcmp(logos + MOVIE_JUMP, "\x90\x90", 2));
    sig_at[SIG_SKIP_INTRO] = intro;
}

static int order, added_at, set_up_at; /* hook_setup_input's calls, in order */
static void fake_add(void *b, void *table) { (void)b; assert(table == mod_cmds); added_at = ++order; }
static void fake_setup_input(void) { set_up_at = ++order; fake_run(NULL, "bind g +use_item"); } /* user.bnd */

int main(int argc, char **argv)
{
    int o[2], rows;
    char *page;
    FILE *f;

    assert(argc == 4 || argc == 5);
    log_file = stdout;

    /* Signature scan: one match is found, two count as two. */
    {
        static BYTE text[2 * SIG_MAX + 64], bytes[SIG_MAX], fixed[SIG_MAX], *at[SIG_COUNT];
        int count[SIG_COUNT], n = parse_sig(signatures[SIG_TURN].sig, bytes, fixed);
        memcpy(text + 7, bytes, n);
        scan_text(text, sizeof text, at, count);
        assert(count[SIG_TURN] == 1 && at[SIG_TURN] == text + 7 && count[SIG_POLL] == 0);
        memcpy(text + 7 + n + 3, bytes, n);
        text[7 + n + 3 + n - 1] ^= fixed[n - 1] ? 0 : 0xff; /* a wildcard byte may differ */
        scan_text(text, sizeof text, at, count);
        assert(count[SIG_TURN] == 2);
    }
    if (argc == 5) { /* the real exe: every value as in build 27330325 */
        HMODULE m = LoadLibraryExA(argv[4], NULL, DONT_RESOLVE_DLL_REFERENCES); /* mapped, not run */
        BYTE *base = (BYTE *)m;
        int n;
        assert(m);
        relocate(base);
        assert(resolve(base, 0, SIG_COUNT) == 0);
        for (int i = 0; i < SIG_COUNT; i++)
            assert(sig_rva[i] == signatures[i].known);
        void **v = find_pointers(base, 7, sig_at[SIG_BOW_EQUIPPED], 10, sig_at[SIG_BOW_ABORT], &n);
        assert(v && (BYTE *)v - base == 0xcc1408);
        assert(bow_pull_ok(base) && base + sig_rva[SIG_SETUP_INPUT_CALL] == sig_at[SIG_MAIN_CMDS] && flags_ok());
        assert(mode_ok() && *sig_at[SIG_MODE_MAKE] == 0xe8 && *sig_at[SIG_MODE_MAKE_INIT] == 0xe8); /* calls */
        assert(*(const double *)(base + sig_rva[SIG_FOV]) == 1.0);
        assert(((BYTE **)(base + sig_rva[SIG_BINDER_VTBL]))[22] == sig_at[SIG_BINDER_ADD]);
        assert(((BYTE **)(base + sig_rva[SIG_BINDER_VTBL]))[31] == sig_at[SIG_BINDER_FIRST]);
        assert(!memcmp(sig_at[SIG_SKIP_LOGOS] + MOVIE_JUMP, "\x74\x12", 2) && /* je, jne: what the pokes replace */
               !memcmp(sig_at[SIG_SKIP_INTRO] + MOVIE_JUMP, "\x75\x0c", 2) &&
               !memcmp(sig_at[SIG_CAPTURE_FILTER] + CAPTURE_SITE, "\xff\xd0\x85\xc0\x0f\x84", 6));
        assert(((void **)(base + sig_rva[SIG_RML_VTBL]))[1] == sig_at[SIG_RML_OPEN] &&
               ((void **)(base + sig_rva[SIG_RML_VTBL]))[2] == sig_at[SIG_RML_CLOSE]);
        for (size_t i = 0; i < OPTION_CMDS; i++) {
            CmdFn *slot = command_slot(base + sig_rva[option_cmds[i].table], option_cmds[i].name);
            assert(slot && (BYTE *)*slot == sig_at[option_cmds[i].handler]);
        }
        /* The startup video skips on the game's own code: each flag patches its own jump only. */
        check_skips(sig_at[SIG_SKIP_LOGOS], sig_at[SIG_SKIP_INTRO]);
        puts("signatures: all match build 27330325");
    }
    {
        static BYTE logos[0x18] = {[MOVIE_JUMP] = 0x74, 0x12}, intro[0x18] = {[MOVIE_JUMP] = 0x75, 0x0c};
        check_skips(logos, intro);
    }
    for (int i = 0; i < SIG_COUNT; i++)
        sig_rva[i] = signatures[i].known;
    bow_vtbl_rva = 0xcc1408;
    exe = VirtualAlloc(NULL, 0xf800000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE); /* the game's data, zeroed */
    assert(exe);
    head_speed = &speed;
    options_status = NULL;

    /* Menu edits: Controls page gets the sensitivity field, Bow Aim row and the Mod Settings link. */
    rows = edit(argv[1], argv[2]);
    printf("controls rows edited: %d\n", rows);
    assert(rows == 3);
    commands_set_up = 0;
    assert(edit(argv[3], "binds.rml") == 1); /* the footer's clicks, but no Bow Zoom key without the command */
    {
        long n;
        char *b = read_file("binds.rml", &n);
        b = realloc(b, n + 1), b[n] = 0;
        assert(strstr(b, "pointer-events: none") && !strstr(b, "+mousefix_zoom"));
        free(b);
    }
    page = mod_page();
    f = fopen("fallback_page.rml", "wb");
    fputs(page, f);
    fclose(f);
    assert(strstr(page, "need the mod's dxgi.dll"));
    free(page);
    commands_set_up = 1;
    assert(edit(argv[3], "binds.rml") == 2);
    {
        long n;
        char *b = read_file("binds.rml", &n);
        b = realloc(b, n + 1), b[n] = 0;
        assert(strstr(b, "command=\"+mousefix_zoom\"") && strstr(b, "command=\"+mousefix_detach\"") &&
               strstr(b, "command=\"+runon\""));
        free(b);
    }
    options_status = "off";
    assert(edit(argv[1], NULL) == 2); /* options off: no link */
    options_status = NULL;
    page = mod_page();
    assert(page);
    f = fopen("mod_page.rml", "wb");
    fputs(page, f);
    fclose(f);
    char *xpage = crosshair_page(); /* the Crosshair page, from Mod Settings, has the crosshair rows */
    assert(xpage && strstr(page, "kex.push_menu('" CROSSHAIR_PAGE "')"));
    f = fopen("crosshair_page.rml", "wb");
    fputs(xpage, f);
    fclose(f);
    for (int i = 1; i < S_COUNT; i++) {
        char id[64];
        if (i == S_KEYS_SET)
            continue; /* a marker, on no page */
        snprintf(id, sizeof id, "id=\"mf_%s\"", settings[i].key);
        assert(!strstr(page, id) != !strstr(xpage, id)); /* on exactly one of the pages */
        assert(!strncmp(settings[i].key, "crosshair", 9) == !!strstr(xpage, id));
        snprintf(id, sizeof id, "mousefix.cfg.%s = ", settings[i].key);
        assert(strstr(xpage, id));
    }
    assert(!strstr(page, "need the mod's dxgi.dll"));
    free(page);
    free(xpage);

    char first_line[64];
    /* Settings: the 3.2 file, then menu changes, saved 0.5 s after the last one (QueryPerformanceFrequency
       is not called here: the self-check sets the tick lengths). */
    idle_ticks = 1000, stale_ticks = 250;
    wcscpy(cfg_path, L"mftest.cfg");
    f = fopen("mftest.cfg", "w");
    fputs("bow_aim_sensitivity 1\n", f);
    fclose(f);
    load_settings();
    assert(SET(S_BOW_AIM) == 1 && SET(S_ZOOM_DELAY) == 3 && SET(S_BLOCK_CANCELS_BOW) == 1);
    const char *bad[] = {"block_toggle=2", "nokey=1", "bow_zoom_delay=abc", "bow_zoom_delay=", "=1",
                         "bow_zoom_delay=3x", "crosshair_opacity=5", "bow_aim_sensitivity=nan", "x",
                         "hud_position=2.5", "block_toggle=0.5", "crosshair_size=4.5"}; /* choices: whole */
    for (size_t i = 0; i < sizeof bad / sizeof *bad; i++)
        menu_setting(bad[i]);
    assert(SET(S_BLOCK_TOGGLE) == 0 && SET(S_ZOOM_DELAY) == 3 && SET(S_CH_OPACITY) == 100 && SET(S_HUD_POS) == 0 &&
           SET(S_CH_SIZE) == 4);
    config_set = fake_config_set;
    scripts_told = 1;
    menu_setting("crosshair=2");
    assert(!strcmp(config_log, "mousefix_crosshair 1 2"));
    menu_setting("bow_zoom_delay=1.25");
    menu_setting("block_toggle=1");
    assert(save_due);
    save_when_due(save_due - 1); /* not yet: nothing written */
    f = fopen("mftest.cfg", "r");
    assert(fgets(first_line, sizeof first_line, f) && fgets(first_line, sizeof first_line, f) == NULL);
    fclose(f);
    save_when_due(save_due);
    assert(!save_due);
    SET(S_BLOCK_TOGGLE) = 0, SET(S_ZOOM_DELAY) = 3, SET(S_CROSSHAIR) = 0, SET(S_BOW_AIM) = 0.25;
    load_settings();
    assert(SET(S_BLOCK_TOGGLE) == 1 && SET(S_ZOOM_DELAY) == 1.25 && SET(S_CROSSHAIR) == 2 && SET(S_BOW_AIM) == 1);
    f = fopen("mftest.cfg", "r");
    char first[64];
    (void)first_line;
    assert(fgets(first, sizeof first, f) && !strcmp(first, "bow_aim_sensitivity 1\n")); /* 3.2 reads line 1 */
    fclose(f);
    /* A quit inside the 0.5 s: SDL_Quit writes it, else process exit does. */
    real_sdl_quit = fake_sdl_quit;
    menu_setting("creep_toggle=1");
    hook_sdl_quit();
    assert(!save_due && quits == 1);
    menu_setting("creep_toggle=0");
    DllMain(NULL, DLL_PROCESS_DETACH, (void *)1);
    assert(!save_due);
    SET(S_CREEP_TOGGLE) = 1;
    load_settings();
    assert(SET(S_CREEP_TOGGLE) == 0 && SET(S_BLOCK_TOGGLE) == 1);
    menu_setting("creep_toggle=1");
    hook_sdl_quit();
    SET(S_CREEP_TOGGLE) = 0;
    load_settings();
    assert(SET(S_CREEP_TOGGLE) == 1);
    menu_setting("creep_toggle=0");
    save_when_due(save_due);
    /* Reset to Defaults: all but bow_aim_sensitivity (Controls page), and saved even with nothing changed. */
    menu_setting("bow_aim_sensitivity=0.5");
    menu_setting("loot_tracker=1");
    menu_setting("crosshair_size=9");
    menu_setting("skip_intro_logos=0");
    SET(S_KEYS_SET) = 1; /* the keys were set once: a reset does not bring them back */
    save_when_due(save_due);
    menu_setting("reset=1");
    assert(save_due && SET(S_BOW_AIM) == 0.5 && SET(S_LOOT) == 0 && SET(S_CH_SIZE) == 4 && SET(S_BLOCK_TOGGLE) == 0);
    for (int i = 1; i < S_COUNT; i++)
        assert(SET(i) == (i == S_KEYS_SET ? 1 : defaults[i]));
    assert(SET(S_SKIP_LOGOS) == 1 && SET(S_SKIP_INTRO) == 1);
    save_when_due(save_due);
    menu_setting("reset=1");
    assert(save_due);
    save_when_due(save_due);
    menu_setting("bow_aim_sensitivity=1");
    save_when_due(save_due);
    assert(strstr(mod_page(), "mousefix.reset(element)") && strstr(menu_head, "reset=1"));
    SET(S_BLOCK_TOGGLE) = 0, SET(S_ZOOM_DELAY) = 3, SET(S_CROSSHAIR) = 0;
    f = fopen("mftest.cfg", "w"); /* a line too long for the buffer is skipped whole */
    fputs("crosshair_gap 1", f);
    for (int i = 0; i < 200; i++)
        fputc(' ', f);
    fputs("crosshair 3\ncrosshair_size 7\n", f);
    fclose(f);
    load_settings();
    assert(SET(S_CROSSHAIR) == 0 && SET(S_CH_SIZE) == 7 && SET(S_CH_GAP) == 2);
    SET(S_CH_SIZE) = 4;
    f = fopen("mftest.cfg", "w"); /* a 3.5 file: the 3.6 keys keep their defaults; a fractional choice is ignored */
    fputs("bow_aim_sensitivity 1\nloot_tracker 1\nhud_position 2.5\nbow_zoom_max 2.75\n", f);
    fclose(f);
    load_settings();
    assert(SET(S_LOOT) == 1 && SET(S_HUD_POS) == 0 && SET(S_ZOOM_MAX) == 2.75 && SET(S_SPEED_TIERS) == 0 &&
           SET(S_HUD_SCALE) == 100 && SET(S_GHOST) == 0 && SET(S_ZOOM_SENS) == 0);
    SET(S_LOOT) = 0, SET(S_ZOOM_MAX) = 3;

    /* Turn: bow drawn (game / 4) becomes bow_aim x normal; sword (game / 2) normal if its slowdown is off. */
    speed = BOW_PULL_SPEED;
    turn_units(-180.0f * 10 / 4, 180.0f * 6 / 4, o);
    assert(o[0] == -10 && o[1] == 6);
    speed = SWORD_SPEED;
    turn_units(-180.0f * 10 / 2, 0, o);
    assert(o[0] == -5); /* slowdown on: as the game */
    SET(S_SWORD_SLOWDOWN) = 0;
    turn_units(-180.0f * 10 / 2, 0, o);
    assert(o[0] == -10);
    options_status = "off"; /* never undone without the options */
    turn_units(-180.0f * 10 / 2, 0, o);
    assert(o[0] == -5);
    options_status = NULL;
    speed = 0x6000;
    turn_units(-180.0f * 10, 0, o);
    assert(o[0] == -10);
    assert(stats.bow == 1 && stats.sword == 3 && stats.slowed == 0);
    SET(S_SWORD_SLOWDOWN) = 1;

    /* Bow zoom: stock 3 s then 1.5/s up to the max; the key zooms at once, also with Bow Zoom off. */
    AT(G_CAMERA, float *) = cam;
    AT(G_BOW_ZOOM, float) = 1;
    AT(G_BOW_ZOOM_ON, int) = 1;
    speed = BOW_PULL_SPEED;
    AT(G_ARM_TIME, float) = 2.9f;
    bow_zoom(1, 1);
    assert(cam[1] == 1 && AT(G_BOW_ZOOM, float) == 1);
    AT(G_ARM_TIME, float) = 3.5f;
    bow_zoom(1, 1);
    AT(G_ARM_TIME, float) = 4.0f;
    bow_zoom(1, 1);
    assert(cam[1] == 1.75f && AT(G_BOW_ZOOM, float) == 1.75f);
    AT(G_ARM_TIME, float) = 9.0f;
    bow_zoom(1, 1);
    assert(cam[1] == 3);
    AT(G_NOW_MS, unsigned) = 10000;
    bow_zoom(0, 0); /* released: zoom-out starts */
    assert(AT(G_ZOOM_OUT_START, float) == 10001 && cam[1] == 3); /* odd: never 0, the "none" value */
    AT(G_NOW_MS, unsigned) = 10100;
    bow_zoom(0, 0);
    assert(fabsf(cam[1] - 2.65f) < 1e-5f);
    AT(G_NOW_MS, unsigned) = 10600;
    bow_zoom(0, 0);
    assert(cam[1] == 1 && AT(G_BOW_ZOOM, float) == 1 && AT(G_ZOOM_OUT_START, float) == 0);
    AT(G_BOW_ZOOM_ON, int) = 0;
    AT(G_ARM_TIME, float) = 0.5f;
    zoom_key = 1;
    bow_zoom(1, 1);
    AT(G_ARM_TIME, float) = 1.0f;
    bow_zoom(1, 1);
    assert(cam[1] == 1.75f);
    speed = 0x3000; /* not fully drawn: no zoom from the key */
    zoom_key = 1;
    bow_zoom(1, 1);
    assert(AT(G_ZOOM_OUT_START, float) == 10601);
    /* A zoom cut off (a load, a weapon switch) and a new draw at an earlier arm time: from 1, not below. */
    speed = BOW_PULL_SPEED;
    AT(G_ARM_TIME, float) = 5.0f;
    bow_zoom(1, 1);
    AT(G_ARM_TIME, float) = 0.2f;
    bow_zoom(1, 1);
    assert(cam[1] >= 1 && cam[1] <= 1.75f);
    AT(G_ARM_TIME, float) = 0.4f;
    bow_zoom(1, 1);
    assert(fabsf(cam[1] - (AT(G_BOW_ZOOM, float))) < 1e-6f && cam[1] > 1);
    zoom_key = 0;
    speed = 0x6000;

    /* Bow Zoom Sens Scaling: the turn divided by the zoom, also on top of Bow Aim Sensitivity. */
    cam[1] = 2;
    turn_units(-180.0f * 10, 0, o);
    assert(o[0] == -10); /* off */
    SET(S_ZOOM_SENS) = 1;
    turn_units(-180.0f * 10, 0, o);
    assert(o[0] == -5);
    speed = BOW_PULL_SPEED;
    SET(S_BOW_AIM) = 0.5;
    turn_units(-180.0f * 40 / 4, 0, o);
    assert(o[0] == -10); /* 40 x 0.5 / 2 */
    cam[1] = 1;
    turn_units(-180.0f * 40 / 4, 0, o);
    assert(o[0] == -20);
    options_status = "off"; /* G_CAMERA is not read without the options */
    cam[1] = 2;
    turn_units(-180.0f * 10, 0, o);
    assert(o[0] == -20);
    options_status = NULL;
    SET(S_ZOOM_SENS) = 0, SET(S_BOW_AIM) = 1, cam[1] = 1, speed = 0x6000;
    carry[0] = carry[1] = 0;

    /* Bow Draw Indicator: the draw bow_zoom gets, as a state the HUD script colors. */
    {
        static const struct { float pull; int attack; const char *last; } steps[] = { /* the last change told */
            {0.1f, 1, "mousefix_bow_draw_state 1 1"}, {0.15f, 1, "mousefix_bow_draw_pct 1 15"},
            {0.16f, 1, "mousefix_bow_draw_state 1 2"}, {0.99f, 1, "mousefix_bow_draw_pct 1 99"},
            {1, 1, "mousefix_bow_draw_state 1 3"}, {1, 0, "mousefix_bow_draw_state 1 0"}};
        options_frame();
        SET(S_CH_BOW_DRAW) = 1;
        for (size_t i = 0; i < sizeof steps / sizeof *steps; i++) {
            AT(G_BOW_ATTACK, int) = steps[i].attack;
            bow_zoom(steps[i].attack, steps[i].pull);
            options_frame();
            assert(!strcmp(config_log, steps[i].last));
        }
        assert(bow_pull == -1);
        SET(S_CH_BOW_DRAW) = 0;
        AT(G_BOW_ATTACK, int) = 0;
    }

    /* Command hooks, with fake game handlers and Bow service. */
    orig_block = fake_block, orig_use = fake_use, orig_jump = fake_jump, orig_creep = fake_creep;
    orig_forward = fake_forward, orig_joyforward = fake_joy, orig_runon = fake_runon;
    climb_state = fake_climb_state, climb_break = fake_climb_break;
    orig_lean[0] = fake_lean0, orig_lean[1] = fake_lean1, orig_lean[2] = fake_lean2;
    on_ground = fake_on_ground;
    AT(G_PLAYER_MODE, BYTE *) = mode;
    AT(G_PLAYER, int) = 5;
    bow_obj[0] = exe + bow_vtbl_rva;
    ((void **)(exe + bow_vtbl_rva))[7] = (void *)fake_equipped;
    ((void **)(exe + bow_vtbl_rva))[10] = (void *)fake_abort;
    AT(G_BOW_SERVICE, void **) = bow_obj;
    options_frame(); /* a mission is on: the player's mode as it is from here */

    /* Toggles off: everything passes through. */
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    press(hook_lean_left, "leanleft", 1), press(hook_lean_left, "leanleft", 0);
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    EXPECT("block:1.0 block:0 use:1.0 use:0 left:1.0 left:0 creep:1.0 creep:0 ");
    call(hook_forward, "4"), call(hook_forward, "0"), call(hook_forward, "-4");
    EXPECT("fwd:4 fwd:0 fwd:-4 ");

    /* Thief 2 Speed Tiers: forward 4 (+walkfast) walks; walk, slow and back keep their values. */
    SET(S_SPEED_TIERS) = 1;
    call(hook_forward, "4"), call(hook_forward, "0"), call(hook_forward, "2"), call(hook_forward, "1"),
        call(hook_forward, "-4");
    EXPECT("fwd:2 fwd:0 fwd:2 fwd:1 fwd:-4 ");
    /* The stick (forward < 0): halved unless Run is held, and Run changes it at once. */
    {
        char joy[] = "joyforward";
        hook_joyforward(joy, "-1", 0), hook_joyforward(joy, "-0.5", 0), hook_joyforward(joy, "0.8", 0);
        EXPECT("joy:-0.5 joy:-0.25 joy:0.8 ");
        hook_joyforward(joy, "-1", 0);
        call(hook_runon, "1.0"), call(hook_runon, "0");
        EXPECT("joy:-0.5 run:1.0 joy:-1 run:0 joy:-0.5 ");
        hook_joyforward(joy, "0", 0);
        call(hook_runon, "1.0"), call(hook_runon, "0");
        EXPECT("joy:0 run:1.0 run:0 ");
        SET(S_SPEED_TIERS) = 0;
        hook_joyforward(joy, "-1", 0);
        call(hook_runon, "1.0"), call(hook_runon, "0");
        EXPECT("joy:-1 run:1.0 run:0 ");
        hook_joyforward(joy, "0", 0);
        calls[0] = 0;
    }

    /* The creep key and Run together, Walk by Default: the game has the first one pressed win, so creep is
       let go and pressed again behind Run. The indicator shows creep by the creep key only. */
    SET(S_SPEED_TIERS) = 1, SET(S_CREEP_TOGGLE) = 1;
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    options_frame();
    assert(!strcmp(config_log, "mousefix_toggle_state 1 1"));
    call(hook_runon, "1.0");
    mode[0x4d] = 1; /* the game: doubled */
    options_frame();
    assert(!strcmp(config_log, "mousefix_toggle_state 1 0"));
    mode[0x4d] = 0;
    call(hook_runon, "0");
    options_frame();
    assert(!strcmp(config_log, "mousefix_toggle_state 1 1"));
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    EXPECT("creep:1.0 creep:0 run:1.0 creep:1.0 run:0 creep:0 ");

    /* Run by Default: forward stays 4, the Run / Walk key is the game's creep, and the creep key also makes
       forward 2. A held forward key and the stick follow at once. */
    SET(S_SPEED_TIERS) = 2;
    call(hook_forward, "4");
    call(hook_runon, "1.0");
    assert(mode[0x4c]);
    options_frame(); /* walking is not creeping */
    assert(!strcmp(config_log, "mousefix_toggle_state 1 0"));
    EXPECT("fwd:4 creep:1.0 fwd:4 ");
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0); /* both: creep */
    EXPECT("creep:1.0 fwd:2 ");
    call(hook_runon, "0"); /* Walk let go: the toggled creep stays */
    EXPECT("creep:1.0 fwd:2 ");
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    EXPECT("creep:0 fwd:4 ");
    call(hook_forward, "0");
    call(hook_runon, "1.0");
    SET(S_SPEED_TIERS) = 0; /* changed while Walk is held: its release still ends the walk */
    call(hook_runon, "0");
    EXPECT("fwd:0 creep:1.0 creep:0 ");
    SET(S_SPEED_TIERS) = 2;
    {
        char joy[] = "joyforward";
        hook_joyforward(joy, "-1", 0);
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        hook_joyforward(joy, "0", 0);
        EXPECT("joy:-1 creep:1.0 joy:-0.5 creep:0 joy:-1 joy:0 ");
    }

    /* A save loads with the creep toggled on and the Walk, forward and stick inputs held: the game makes a
       new mode, at no speed. Nothing stays latched, and the next creep press creeps. */
    {
        static BYTE loaded[0x60];
        char joy[] = "joyforward";
        call(hook_forward, "4"), hook_joyforward(joy, "-1", 0), call(hook_runon, "1.0");
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        assert(creeping() && walk_held);
        calls[0] = 0;
        options_frame(); /* the same mode: nothing */
        EXPECT("");
        AT(G_PLAYER_MODE, BYTE *) = loaded;
        AT(G_PLAYER, int) = 0;
        options_frame(); /* still loading */
        assert(creeping());
        AT(G_PLAYER, int) = 5;
        options_frame();
        EXPECT("creep:0 ");
        assert(!creep_on && !walk_held && !AT(G_CREEP_HELD, int) && forward_key == 0 && joy_forward == 0);
        call(hook_runon, "0"); /* the Walk key let go after the load */
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        EXPECT("run:0 creep:1.0 "); /* creeps, and starts no walk by itself */
        assert(creeping());
        menu_setting("creep_toggle=0"); /* turned off while creeping: lets go */
        EXPECT("creep:0 ");
        assert(!creep_on && !AT(G_CREEP_HELD, int));
        AT(G_PLAYER_MODE, BYTE *) = mode;
        options_frame();
        EXPECT("");
    }
    /* A load that makes the new mode where the old one was: the address tells nothing, the call that
       makes it does, and every key the module follows counts as let go. */
    {
        char joy[] = "joyforward";
        make_mode = fake_make_mode;
        SET(S_CREEP_TOGGLE) = 1;
        call(hook_forward, "4"), hook_joyforward(joy, "-1", 0), call(hook_runon, "1.0");
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        press(hook_use, "use_weapon", 1), press(hook_jump, "jump", 1);
        zoom_key = 1, keep_block = keep_lean[1] = 1;
        assert(creeping() && walk_held && run_held && use_down && jump_key);
        calls[0] = 0;
        hook_make_mode();
        EXPECT("make:- ");
        options_frame();
        EXPECT("creep:0 ");
        assert(!creep_on && !walk_held && !run_held && !use_down && !jump_key && !zoom_key && !keep_block &&
               !keep_use && !keep_creep && !keep_lean[1] && lean_held == -1 && forward_key == 0 && joy_forward == 0);
        options_frame(); /* told once */
        EXPECT("");
        press(hook_use, "use_weapon", 0), press(hook_jump, "jump", 0); /* the keys' own releases still pass */
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
        EXPECT("use:0 jump:0 creep:1.0 "); /* and the next creep press creeps */
        press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0), call(hook_runon, "0");
        calls[0] = 0;
    }
    SET(S_SPEED_TIERS) = 0, SET(S_CREEP_TOGGLE) = 0;

    /* Default keys: bound once, only where the command has no key and the key is free; binddef always. */
    {
        void *vtbl[32] = {0}, *binder[] = {exe + sig_rva[SIG_BINDER_VTBL]};
        static BYTE row[0x200];
        MsvcString *command = (MsvcString *)(row + ROW_COMMAND), *label = (MsvcString *)(row + ROW_LABEL);
        unsigned mods = 1;

        vtbl[12] = (void *)fake_run, vtbl[27] = (void *)fake_context_set;
        vtbl[28] = (void *)fake_context_get, vtbl[31] = (void *)fake_first_key;
        memcpy(binder[0], vtbl, sizeof vtbl);
        AT(G_BINDER, void **) = binder;
        assert(find_binder() == binder);
        fake_run(NULL, "bind t +leanleft"), fake_run(NULL, "bind h +mousefix_detach");
        SET(S_KEYS_SET) = 0, save_due = 0;
        set_default_keys(binder);
        assert(!strcmp(key_command(binder, "f"), "+runon") && !key_command(binder, "g") && context == 0);
        assert(!strcmp(key_command(binder, "t"), "+leanleft") && SET(S_KEYS_SET) == 1 && keys_unsaved &&
               !save_due); /* not saved before the game writes user.bnd */
        assert(!strcmp(bound[bound_index("g")].def, "+mousefix_detach"));
        bound[bound_index("f")].cmd[0] = 0; /* cleared by the player: stays so */
        set_default_keys(binder);
        assert(!key_command(binder, "f"));
        /* Another setting saved meanwhile, then a crash: the file has the keys as not set, so the next
           start binds them again; a quit saves that they are. */
        menu_setting("loot_tracker=1");
        save_when_due(save_due);
        keys_unsaved = 0, SET(S_KEYS_SET) = 1; /* the next start */
        load_settings();
        assert(SET(S_KEYS_SET) == 0 && SET(S_LOOT) == 1);
        set_default_keys(binder);
        assert(keys_unsaved && !save_due);
        hook_sdl_quit();
        assert(!keys_unsaved && !save_due);
        SET(S_KEYS_SET) = 0;
        load_settings();
        assert(SET(S_KEYS_SET) == 1);
        menu_setting("loot_tracker=0");
        save_when_due(save_due);

        /* The input set-up: the module's commands before the game's (which reads user.bnd), then the keys. */
        memset(bound, 0, sizeof bound);
        ((void **)binder[0])[22] = (void *)fake_add;
        setup_input = fake_setup_input;
        SET(S_KEYS_SET) = 0, commands_set_up = 0;
        hook_setup_input();
        assert(commands_set_up && added_at == 1 && set_up_at == 2);
        assert(!strcmp(key_command(binder, "g"), "+use_item") && !strcmp(key_command(binder, "t"), "+mousefix_zoom"));
        AT(G_BINDER, void **) = NULL; /* no binder: the game's set-up still runs */
        hook_setup_input();
        assert(added_at == 1 && set_up_at == 3);
        AT(G_BINDER, void **) = binder;
        memset(bound, 0, sizeof bound);
        fake_run(NULL, "bind t +leanleft"), fake_run(NULL, "bind h +mousefix_detach");
        save_when_due(save_due);

        /* Without the dxgi.dll start the page has none of the module's rows; their names are known still. */
        {
            char *page_was = binds_page, name[96];
            binds_page = NULL;
            action_label("+mousefix_zoom", name, sizeof name), assert(!strcmp(name, "Bow Zoom"));
            action_label("+mousefix_detach", name, sizeof name), assert(!strcmp(name, "Rope/Ladder Safe Detach"));
            action_label("+runon", name, sizeof name), assert(!strcmp(name, "Run / Walk"));
            action_label("+walkfast", name, sizeof name), assert(!strcmp(name, "+walkfast"));
            binds_page = page_was;
        }

        /* The warning: a key in use shows its action and is taken by a second press, not at once. */
        bind_redraw = fake_redraw;
        idle_ticks = qpc_second();
        *command = (MsvcString){.u.ptr = "+runon", .size = 6, .cap = 31};
        *label = (MsvcString){.u.ptr = "Run", .size = 3, .cap = 31};
        *(int *)(row + ROW_FILTER) = 2;
        AT(G_BIND_ROW, BYTE *) = row;
        AT(G_BIND_STARTED, double) = 1;
        assert(!capture_key("k", &mods)); /* free */
        /* The game translates the name at the start (seen live: "Move Forward uses ..."). */
        assert(capture_key("t", &mods) && !strcmp(shown, "$bind:leanleft uses this key: press it again to replace"));
        assert(!strcmp(label->u.ptr, "Run") && mods == 1);
        assert(capture_key("t", &mods)); /* too soon */
        assert(capture_key("h", &mods) && strstr(shown, "Rope/Ladder Safe Detach uses this key")); /* another key */
        Sleep(CONFIRM_MS + 50);
        assert(capture_key("t", &mods)); /* asks anew */
        Sleep(CONFIRM_MS + 50);
        assert(!capture_key("t", &mods));
        AT(G_BIND_STARTED, double) = 2; /* another capture */
        assert(capture_key("t", &mods));
        fake_run(NULL, "bind t+ctrl +mousefix_zoom");
        assert(capture_key("t+ctrl", &mods) && strstr(shown, "Bow Zoom uses this key"));
        assert(capture_key("ctrl", &mods) && mods == 0); /* its Ctrl, let go */
        assert(!capture_key("ctrl", &mods)); /* pressed anew: a free key like any other */
        fake_run(NULL, "bind t +runon");
        assert(!capture_key("t", &mods)); /* the row's own key */
        fake_run(NULL, "bind t +leanleft");
        *(int *)(row + ROW_FILTER) = 1; /* gamepad rows as in the game */
        assert(!capture_key("t", &mods));
        AT(G_BIND_ROW, BYTE *) = NULL;
        assert(!capture_key("t", &mods));
        AT(G_BINDER, void **) = NULL;
        idle_ticks = 1000;
    }

    /* Safe Detach: only while climbing (after the game's climb state update), with no push, then no grab
       by the player for a while; a release, input off (mode 7) or no climb does nothing. */
    call(detach_command, "1.0");
    EXPECT("state:- ");
    assert(!grab_blocked(5));
    AT(G_CLIMBING, int) = 1;
    call(detach_command, "0");
    *(int *)(mode + 0x24) = 7;
    call(detach_command, "1.0");
    EXPECT("");
    *(int *)(mode + 0x24) = 0;
    AT(G_INPUT_LOCK, int) = 1; /* the game's movement commands ignore input then */
    call(detach_command, "1.0");
    EXPECT("");
    AT(G_INPUT_LOCK, int) = 0;
    call(detach_command, "1.0");
    EXPECT("state:- break:5,0,0 ");
    assert(grab_blocked(5) && !grab_blocked(6) && !grab_blocked(0));
    regrab_until = now_ticks() - 1;
    assert(!grab_blocked(5));
    AT(G_CLIMBING, int) = 0;

    /* Block Cancels Bow: no block reaches the game, the arrow is aborted, nothing stays latched. */
    SET(S_BLOCK_TOGGLE) = 1;
    AT(G_BOW_ATTACK, int) = 1;
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    EXPECT("");
    assert(abort_calls == 1 && !block_latched);
    press(hook_use, "use_weapon", 1); /* held, no Bow Aim Toggle: the release is sent at once, */
    AT(G_BOW_ATTACK, int) = 1;
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    EXPECT("use:1.0 use:0 ");
    press(hook_use, "use_weapon", 0); /* and the button's own release never shoots */
    EXPECT("");
    assert(abort_calls == 2 && !block_latched && !keep_use);
    equipped = 0, AT(G_SWORD_OUT, int) = 1; /* back to the sword: block works as a toggle */
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    EXPECT("block:1.0 ");
    assert(block_latched);
    AT(G_BLOCKING, int) = 1;
    press(hook_block, "block", 1), press(hook_block, "block", 0); /* second press ends it */
    EXPECT("block:0 ");
    assert(!block_latched);
    AT(G_BLOCKING, int) = 0;
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    press(hook_use, "use_weapon", 1); /* an attack ends a toggled block */
    press(hook_use, "use_weapon", 0);
    EXPECT("block:1.0 block:0 use:1.0 use:0 ");
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    AT(G_SWORD_OUT, int) = 0; /* sword put away while blocking */
    options_frame();
    EXPECT("block:1.0 block:0 ");
    assert(!block_latched);
    AT(G_SWORD_OUT, int) = 1;
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    menu_setting("block_toggle=0"); /* turned off while blocking: the kept release goes out */
    EXPECT("block:1.0 block:0 ");
    assert(!block_latched && SET(S_BLOCK_TOGGLE) == 0);
    AT(G_SWORD_OUT, int) = 0;

    /* Bow Aim Toggle: click draws, the next click shoots; Block cancels a toggled draw. */
    equipped = 1;
    SET(S_BOW_AIM_TOGGLE) = 1;
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    AT(G_BOW_ATTACK, int) = 1;
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    EXPECT("use:1.0 use:0 ");
    AT(G_BOW_ATTACK, int) = 0;
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    AT(G_BOW_ATTACK, int) = 1;
    press(hook_block, "block", 1), press(hook_block, "block", 0);
    EXPECT("use:1.0 use:0 ");
    assert(abort_calls == 3 && !aim_latched);
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0); /* a draw that ended on its own: */
    AT(G_BOW_ATTACK, int) = 0;                                              /* the next click draws anew */
    press(hook_use, "use_weapon", 1);
    EXPECT("use:1.0 use:0 use:1.0 ");
    press(hook_use, "use_weapon", 0);
    EXPECT("");
    menu_setting("bow_aim_toggle=0"); /* turned off while drawn: the kept release goes out */
    EXPECT("use:0 ");
    assert(!aim_latched && SET(S_BOW_AIM_TOGGLE) == 0);
    keep_use = 0;
    /* The bow put away drawn (a weapon switch): the toggle lets it go, and the sword's attack is its own. */
    SET(S_BOW_AIM_TOGGLE) = 1;
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    options_frame(); /* the bow is still out: the draw stays */
    EXPECT("use:1.0 ");
    assert(aim_latched && !strcmp(config_log, "mousefix_toggle_state 1 32"));
    equipped = 0;
    options_frame();
    EXPECT("use:0 ");
    assert(!aim_latched && !keep_use && !strcmp(config_log, "mousefix_toggle_state 1 0"));
    press(hook_use, "use_weapon", 1), press(hook_use, "use_weapon", 0);
    EXPECT("use:1.0 use:0 ");
    equipped = 1, SET(S_BOW_AIM_TOGGLE) = 0;

    /* Lean Toggle: press leans, the same key ends it, another key switches at once. */
    SET(S_LEAN_TOGGLE) = 1;
    press(hook_lean_left, "leanleft", 1), press(hook_lean_left, "leanleft", 0);
    assert(mode[0x4e] && lean_held == 0);
    press(hook_lean_right, "leanright", 1), press(hook_lean_right, "leanright", 0);
    assert(mode[0x4e] && lean_held == 1);
    press(hook_lean_forward, "leanforward", 1), press(hook_lean_forward, "leanforward", 0);
    press(hook_lean_forward, "leanforward", 1), press(hook_lean_forward, "leanforward", 0);
    assert(!mode[0x4e] && lean_held == -1);
    EXPECT("left:1.0 right:1.0 forward:1.0 forward:0 ");
    press(hook_lean_left, "leanleft", 1);
    mode[0x4e] = 0; /* the game ended the lean itself */
    press(hook_lean_left, "leanleft", 0), press(hook_lean_left, "leanleft", 1);
    EXPECT("left:1.0 left:1.0 ");
    press(hook_lean_left, "leanleft", 0);
    press(hook_lean_left, "leanleft", 1), press(hook_lean_left, "leanleft", 0);
    EXPECT("left:0 ");
    press(hook_lean_right, "leanright", 1), press(hook_lean_right, "leanright", 0);
    menu_setting("lean_toggle=0"); /* turned off while leaning: the lean ends */
    EXPECT("right:1.0 right:0 ");
    assert(lean_held == -1 && !mode[0x4e]);
    menu_setting("lean_toggle=1");
    press(hook_lean_left, "leanleft", 1), press(hook_lean_left, "leanleft", 0);
    mode[0x4e] = 0; /* ended by the game: nothing to let go */
    menu_setting("lean_toggle=0");
    EXPECT("left:1.0 ");
    assert(lean_held == -1);

    /* Creep Toggle. */
    SET(S_CREEP_TOGGLE) = 1;
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    assert(mode[0x4c]);
    options_frame(); /* Toggle Indicators: creep is bit 0 */
    assert(!strcmp(config_log, "mousefix_toggle_state 1 1"));
    press(hook_creep, "creepon", 1), press(hook_creep, "creepon", 0);
    assert(!mode[0x4c]);
    EXPECT("creep:1.0 creep:0 ");
    SET(S_CREEP_TOGGLE) = 0;

    /* Auto Bunny Hop: jump held, a landing jumps again; Mantle While Hopping off clears jump held. */
    SET(S_BHOP) = 1;
    press(hook_jump, "jump", 1);
    ground = 0, options_frame();
    ground = 1, options_frame();
    options_frame();
    EXPECT("jump:1.0 jump:1.0 ");
    mode[0x4b] = 1;
    SET(S_BHOP_MANTLE) = 0;
    ground = 0, options_frame();
    ground = 1, options_frame();
    assert(!mode[0x4b]);
    press(hook_jump, "jump", 0);
    ground = 0, options_frame();
    ground = 1, options_frame();
    EXPECT("jump:1.0 jump:0 ");

    puts("all checks passed");
    return 0;
}
