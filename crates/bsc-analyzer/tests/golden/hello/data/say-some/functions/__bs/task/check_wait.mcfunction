scoreboard players set #__bs_kind bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].wait_kind run execute store result score #__bs_kind bs.__tasks run data get storage bs:__tasks current.frames[0].wait_kind
execute if score #__bs_kind bs.__tasks matches 1 run function say-some:__bs/task/check_wait_ticks
execute if score #__bs_kind bs.__tasks matches 2 run function say-some:__bs/task/check_wait_until
execute if score #__bs_kind bs.__tasks matches 3 run function say-some:__bs/task/check_wait_task
