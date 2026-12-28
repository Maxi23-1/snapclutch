-- Lets the bench save the replay without a hotkey or a network port: it makes a file called `save`.
obs = obslua

local folder = ""

local function tell(name, text)
    local file = io.open(folder .. "/" .. name, "w")
    if file then
        file:write(text)
        file:close()
    end
end

local function on_event(event)
    if event == obs.OBS_FRONTEND_EVENT_REPLAY_BUFFER_STARTED then
        tell("ready", "yes")
    elseif event == obs.OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVED then
        tell("saved", obs.obs_frontend_get_last_replay())
    end
end

local function look()
    local file = io.open(folder .. "/save", "r")
    if file then
        file:close()
        os.remove(folder .. "/save")
        obs.obs_frontend_replay_buffer_save()
    end
end

function script_load(settings)
    folder = obs.obs_data_get_string(settings, "folder")
    obs.obs_frontend_add_event_callback(on_event)
    obs.timer_add(look, 250)
end
