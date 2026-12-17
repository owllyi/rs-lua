local stations = ...
local sensor = require("sensor")
local meter <close> = Meter.new()
local clipped = 0
for _, station in ipairs(stations) do
  local reading = sensor.read(station)
  local value, changed = sensor.bounded(reading, sensor.MAX)
  if changed then clipped = clipped + 1 end
  meter:add(value)
end
return meter.count, meter.total, clipped
