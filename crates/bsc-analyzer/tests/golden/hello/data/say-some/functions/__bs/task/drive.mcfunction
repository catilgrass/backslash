function say-some:__bs/task/load_dispatch
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 if score #__bs_failed bs.__runtime matches 1 run function say-some:__bs/task/save_dispatch
execute if score #__bs_status bs.__tasks matches 1 if score #__bs_failed bs.__runtime matches 1 run function say-some:__bs/task/cancel_propagated
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute unless score #__bs_status bs.__tasks matches 1 run return 0
scoreboard players set #__bs_action bs.__tasks 0
execute if data storage bs:__tasks current.action run execute store result score #__bs_action bs.__tasks run data get storage bs:__tasks current.action
execute if score #__bs_action bs.__tasks matches 1 run function say-some:__bs/task/drive_frame_complete
execute if score #__bs_action bs.__tasks matches 3 run function say-some:__bs/task/drive_run_child
execute if score #__bs_action bs.__tasks matches 5 run data modify storage bs:__tasks current.action set value 0
execute if score #__bs_action bs.__tasks matches 5 run function say-some:__bs/task/drive
