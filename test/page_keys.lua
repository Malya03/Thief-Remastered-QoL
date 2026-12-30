-- SPDX-License-Identifier: MPL-2.0
-- Self-check of the Mod Settings page's key wrapper (mousefix.page) and the Crosshair page's preview
-- (mousefix.shape, mousefix.preview), with stub menu tables and elements.
-- Run in the folder where mftest.exe wrote mod_page.rml, fallback_page.rml and crosshair_page.rml: lua page_keys.lua (Lua 5.1 to 5.4, LuaJIT).
local f = assert(io.open('mod_page.rml', 'rb'))
local script = assert(f:read('*a'):match('<script>\n(.-)</script>'))
f:close()

rmlui = {key_identifier = {BACK = 'back', JOY_FACE_UP = 'y', PRIOR = 'prior'}}
kex = {path = 'menu/options_mousefix.rml'}
function kex.get_document_path() return kex.path end
Log = {logtype = {}}
local logged = {}
function Log.Message(_, text) logged[#logged + 1] = text end

local calls = {}
local function page_load(path) -- an options page load: the template's options.lua, then the page's head script
    kex.path = path
    options = {}
    function options.on_keydown(ev) calls[#calls + 1] = ev.parameters.key_identifier end
    assert((loadstring or load)(script))()
end
local function key(k) options.on_keydown({parameters = {key_identifier = k}}) end

page_load('menu/options_controls.rml')
key('back')
assert(#calls == 1, 'Revert must still work on Controls')
page_load('menu/options_mousefix.rml')
local stock = options.mousefix_stock
mousefix.page() -- a second call without options.lua running: no second wrap
assert(options.mousefix_stock == stock)
key('back'); key('y')
assert(#calls == 1, 'Revert reached the stock handler on Mod Settings')
assert(logged[#logged] == 'thief_mousefix: Revert key ignored on a thief_mousefix page')
key('prior')
assert(#calls == 2 and calls[2] == 'prior', 'tab keys must still reach the stock handler')
kex.path = 'menu/options_controls.rml' -- popped back to Controls, shown again, not reloaded
key('back')
assert(#calls == 3 and calls[3] == 'back', 'Revert must still work on Controls')
options = nil
assert((loadstring or load)(script))() -- no options table (a changed template): no error

-- Crosshair page: the preview, from the page's values and from changes.
f = assert(io.open('crosshair_page.rml', 'rb'))
local page = f:read('*a')
f:close()
local scripts = {}
for sc in page:gmatch('<script>\n(.-)</script>') do scripts[#scripts + 1] = sc end
assert(page:find('id="mf_crosshair_bow_draw"', 1, true), 'Bow Draw Indicator row')
for _, name in ipairs({'mod_page.rml', 'fallback_page.rml', 'crosshair_page.rml'}) do
    f = assert(io.open(name, 'rb'))
    for h in f:read('*a'):gmatch('<options_header>(.-)</options_header>') do -- 51: the longest seen on one line, live
        assert(#h <= 51, 'header wraps over its rule: ' .. h)
    end
    f:close()
end
assert(#scripts == 2 and scripts[1] == script)
page_load('menu/options_crosshair.rml')
key('back')
assert(#calls == 3, 'Revert reached the stock handler on the Crosshair page')
assert((loadstring or load)(scripts[2]))()
assert(mousefix.cfg.crosshair == 0 and #mousefix.colors == 8)
local function element()
    local e = {children = {}, style = {}}
    function e.AppendChild(self, c) self.children[#self.children + 1] = c return c end
    return setmetatable(e, {__newindex = function(t, k, v)
        if k == 'inner_rml' then rawset(t, 'children', {}) rawset(t, 'text', v) else rawset(t, k, v) end
    end})
end
local box = element()
local doc = {context = {dimensions = {y = 1440}}} -- 3 px a HUD unit
function doc:GetElementById(id) if id == 'mf_preview' then return box end end
function doc:CreateElement(tag) assert(tag == 'div') return element() end
function doc.context:LoadDocument(name) doc.sent = name end
local function parts(n) return box.children[2 * n + 1].children[2].children end -- frame n, its crosshair layer
local function px(e) return {tonumber((e.style.left:gsub('px', ''))), tonumber((e.style.top:gsub('px', ''))),
    tonumber((e.style.width:gsub('px', ''))), tonumber((e.style.height:gsub('px', ''))), e.style['background-color']} end
options.on_show(doc) -- shown: drawn
assert(#box.children == 4 and #parts(0) == 0 and box.children[2].text:find('Original'), 'Original: nothing drawn')
local control = {owner_document = doc}
function control:GetAttribute(name) return 'mf_x' end
local function set(k, v) mousefix.set({parameters = {value = v}}, control, k) end
set('crosshair', 2) -- Cross, 1 px lines, gap 2, length 4, grey; brighter on what can be used
assert(doc.sent == 'thief_mousefix:crosshair=2' and mousefix.cfg.crosshair == 2)
assert(#parts(0) == 4 and #parts(1) == 4)
local r = px(parts(0)[1]) -- right: from 2 to 6 units, 1 px high, at the center (120 px of 240)
assert(r[1] == 126 and r[2] == 120 and r[3] == 13 and r[4] == 1 and r[5] == '#969696', table.concat(r, ' '))
assert(px(parts(1)[1])[5] == '#ffffff')
set('crosshair_highlight', 2) -- Color + Expand: 2 units more gap when highlighted
assert(px(parts(1)[1])[1] == 132 and px(parts(0)[1])[1] == 126)
local counts = {[1] = 1, [2] = 4, [3] = 5, [4] = 1, [5] = 2, [6] = 3, [7] = 4, [8] = 6}
for t = 0, 3 do
    set('crosshair_thickness', t)
    for st = 1, 8 do
        set('crosshair', st)
        assert(#parts(0) == counts[st], st .. ' ' .. t .. ': ' .. #parts(0))
        set('crosshair_outline', 2)
        local rings = (st == 4 or st == 5) and 3 or 0 -- a circle's outline: 4 circles, less the 1 that is too small
        assert(#parts(0) == 2 * counts[st] + rings, st .. ' ' .. t .. ' outlined: ' .. #parts(0))
        local first = parts(0)[1] -- the outline first, under the rest
        assert(px(first)[5] == '#000000' or first.style.border == '1px #000000')
        set('crosshair_outline', 0)
    end
end
set('crosshair', 4)
local ring = parts(0)[1]
assert(ring.style.border == '1px #969696' and ring.style['border-radius'] == '12px')

-- A number typed into a value box: rounded where the setting takes whole numbers only, kept elsewhere.
local function typed(id, step, value)
    local slider, field = {id = id, min = '1', max = '20', step = step, value = '7'}, {['data-slider'] = id, value = value}
    for _, e in ipairs({slider, field}) do
        function e:GetAttribute(name) return self[name] end
        function e:SetAttribute(name, v) self[name] = v end
    end
    field.owner_document = {GetElementById = function(_, name) return name == id and slider or nil end}
    mousefix.apply(field)
    assert(slider.value == field.value)
    return field.value
end
assert(typed('mf_crosshair_size', '1', '4.5') == '5' and typed('mf_crosshair_size', '1', '99') == '20')
assert(typed('mf_bow_zoom_max', '0.25', '2,75') == '2.75' and typed('fov', '1', '10.5') == '10.5')
for _, line in ipairs(logged) do assert(not line:find('preview:'), line) end
print('page key checks passed')
