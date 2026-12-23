-- Lights in your own network, without any account: WLED, Tasmota and Shelly.

local function host()
  return yfph.setting("host") or error("Type the address of the light in Automations first.", 0)
end

-- What each kind of light wants to hear.
local kinds = {
  wled = function(what)
    local say = {
      on = { on = true },
      off = { on = false },
      toggle = { on = "t" },
      dim = { on = true, bri = 85 },
    }
    yfph.send("POST", "http://" .. host() .. "/json/state", yfph.text(say[what]))
  end,
  tasmota = function(what)
    local say = { on = "Power%20On", off = "Power%20Off", toggle = "Power%20Toggle", dim = "Dimmer%2033" }
    yfph.get("http://" .. host() .. "/cm?cmnd=" .. say[what])
  end,
  shelly = function(what)
    if what == "dim" then
      yfph.get("http://" .. host() .. "/rpc/Light.Set?id=0&on=true&brightness=33")
    elseif what == "toggle" then
      yfph.get("http://" .. host() .. "/rpc/Switch.Toggle?id=0")
    else
      yfph.get("http://" .. host() .. "/rpc/Switch.Set?id=0&on=" .. tostring(what == "on"))
    end
  end,
}

for _, what in ipairs({ "on", "off", "toggle", "dim" }) do
  yfph.on(what, function()
    local kind = string.lower(yfph.setting("kind") or "wled")
    local go = kinds[kind] or error("The kind of light is wled, tasmota or shelly.", 0)
    go(what)
  end)
end
