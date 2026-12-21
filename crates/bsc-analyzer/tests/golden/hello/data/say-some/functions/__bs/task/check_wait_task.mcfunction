scoreboard players set #__bs_handle bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].wait_handle run execute store result score #__bs_handle bs.__tasks run data get storage bs:__tasks current.frames[0].wait_handle
function say-some:__bs/task/probe_handle
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks peek.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks peek.status
execute if score #__bs_status bs.__tasks matches 2 run function say-some:__bs/task/check_wait_task_done
execute if score #__bs_status bs.__tasks matches 3 run data modify storage bs:__tasks current.cancel_propagated set value 1b
execute if score #__bs_status bs.__tasks matches 3 run scoreboard players set #__bs_ready bs.__tasks 1
