-- Draws what the Mantel app last wrote to widget.json.
-- The countdown is computed here from an end time, so it keeps going on its own.

local path, lastKey, lastRaw

function Initialize()
    path = SELF:GetOption('File')
    lastKey = ''
    lastRaw = '{"mode":"idle"}'
end

local function read()
    local file = io.open(path, 'r')
    if not file then return lastRaw end
    local raw = file:read('*a')
    file:close()
    if raw and raw:find('"mode"') then lastRaw = raw end
    return lastRaw
end

local function number(raw, key)
    return tonumber(raw:match('"' .. key .. '"%s*:%s*(-?[%d%.]+)')) or 0
end

-- The JSON string that starts at `i`, just past its opening quote, with escapes undone.
-- Also returns where its closing quote is.
local function quoted(raw, i)
    local out = {}
    while i <= #raw do
        local c = raw:sub(i, i)
        if c == '"' then break end
        if c == '\\' then
            i = i + 1
            c = raw:sub(i, i)
            if c == 'u' then
                local code = tonumber(raw:sub(i + 1, i + 4), 16) or 63
                c, i = code < 128 and string.char(code) or '?', i + 4
            end
        end
        out[#out + 1] = c
        i = i + 1
    end
    return table.concat(out), i
end

-- A JSON string value. Empty if the key is missing.
local function str(raw, key)
    local start = select(2, raw:find('"' .. key .. '"%s*:%s*"'))
    if not start then return '' end
    return (quoted(raw, start + 1))
end

-- The first entry of "alarms" ([[end, label], ...], soonest first) that is still ahead.
-- The app lists a week of them, so the widget moves on by itself when one passes.
local function nextAlarm(raw, now)
    local i = select(2, raw:find('"alarms"%s*:%s*%['))
    while i do
        local _, open, at = raw:find('^%s*%]?%s*,?%s*%[%s*(%d+)%s*,%s*"', i + 1)
        if not open then return nil end
        local label, close = quoted(raw, open + 1)
        if tonumber(at) > now then return tonumber(at), label end
        i = close
    end
end

-- "5:42:10" above an hour, "24:05" below.
local function countdown(seconds)
    seconds = math.floor(seconds)
    local h, m, s = math.floor(seconds / 3600), math.floor(seconds % 3600 / 60), seconds % 60
    if h > 0 then return string.format('%d:%02d:%02d', h, m, s) end
    return string.format('%d:%02d', m, s)
end

-- "2d 1h", "3h 12m", "42m"
local function distance(seconds)
    local minutes = math.max(1, math.ceil(seconds / 60))
    if minutes >= 1440 then
        return string.format('%dd %dh', math.floor(minutes / 1440), math.floor(minutes % 1440 / 60))
    elseif minutes >= 60 then
        return string.format('%dh %02dm', math.floor(minutes / 60), minutes % 60)
    end
    return minutes .. 'm'
end

function Update()
    local raw = read()
    local mode = raw:match('"mode"%s*:%s*"(%a+)"') or 'idle'
    local now = os.time()
    local text, share, glyph, strength, accent = '', 0, 'Clock', 1, false
    -- Shown on hover, for whichever timer or alarm the widget is showing.
    local label = str(raw, 'label')

    if mode == 'timer' then
        local left = math.max(0, number(raw, 'end') - now)
        text, glyph = countdown(left), 'Ring'
        share = left / math.max(1, number(raw, 'total'))
    elseif mode == 'paused' then
        local left = number(raw, 'remaining')
        text, glyph, strength = countdown(left), 'Ring', 0.45
        share = left / math.max(1, number(raw, 'total'))
    elseif mode == 'alarm' then
        local at, name = nextAlarm(raw, now)
        if at then text, glyph, label = distance(at - now), 'Bell', name end
    elseif mode == 'ringing' then
        text, glyph, accent = str(raw, 'text'), 'Bell', true
    end

    -- The ring is blue until a quarter is left, then orange.
    local ring = share <= 0.25 and 'Accent' or 'Blue'
    local light = SKIN:GetMeasure('Theme'):GetValue() == 1
    local key = table.concat({ text, glyph, strength, tostring(accent), tostring(light), ring, label }, '|')
    if key ~= lastKey then
        lastKey = key
        local ink = light and '0,0,0' or '255,255,255'
        local colour = accent and SKIN:GetVariable('Accent') or ink
        local scale = tonumber(SKIN:GetVariable('Scale')) or 1

        SKIN:Bang('!SetVariable', 'HoverInk', ink)
        SKIN:Bang('!SetOption', 'Text', 'Text', text)
        SKIN:Bang('!SetOption', 'Hit', 'ToolTipText', label)
        SKIN:Bang('!SetOption', 'Hit', 'ToolTipHidden', label == '' and 1 or 0)
        SKIN:Bang('!SetOption', 'Text', 'FontColor', colour .. ',' .. math.floor(235 * strength))
        SKIN:Bang('!SetOption', 'Track', 'LineColor', ink .. ',' .. math.floor(46 * strength))
        SKIN:Bang('!SetOption', 'Arc', 'LineColor', SKIN:GetVariable(ring) .. ',' .. math.floor(255 * strength))
        SKIN:Bang('!SetOption', 'Bell', 'FontColor', colour .. ',210')
        SKIN:Bang('!SetOption', 'Clock', 'FontColor', ink .. ',255')
        for _, meter in ipairs({ 'Track', 'Arc' }) do
            SKIN:Bang(glyph == 'Ring' and '!ShowMeter' or '!HideMeter', meter)
        end
        SKIN:Bang(glyph == 'Bell' and '!ShowMeter' or '!HideMeter', 'Bell')
        SKIN:Bang(glyph == 'Clock' and '!ShowMeter' or '!HideMeter', 'Clock')

        -- Size the hover pill to the text.
        SKIN:Bang('!UpdateMeter', 'Text')
        local meter = SKIN:GetMeter('Text')
        local width = text == '' and 32 * scale or meter:GetX() + meter:GetW() + 10 * scale
        SKIN:Bang('!SetVariable', 'BgW', math.ceil(width))
        SKIN:Bang('!UpdateMeter', '*')
        SKIN:Bang('!Redraw')
    end

    return share
end
