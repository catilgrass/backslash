scoreboard players set #__bs_handle bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].wait_handle run execute store result score #__bs_handle bs.__tasks run data get storage bs:__tasks current.frames[0].wait_handle
function say-some:__bs/task/release_handle
scoreboard players set #__bs_dest bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].await_dest_slot run execute store result score #__bs_dest bs.__tasks run data get storage bs:__tasks current.frames[0].await_dest_slot
