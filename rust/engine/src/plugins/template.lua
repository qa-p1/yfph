-- "Say hello" is now a step for deck buttons and automations.
yfph.on("hello", function()
  print("Hello, " .. (yfph.setting("name") or "you"))
  yfph.trigger("greeted")
end)
