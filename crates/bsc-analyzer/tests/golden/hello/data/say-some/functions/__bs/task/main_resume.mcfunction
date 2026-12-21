function say-some:__bs/task/prepare_segment
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel run function say-some:__bs/task/cancel_current
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel_propagated run function say-some:__bs/task/cancel_propagated
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 if score #__bs_failed bs.__runtime matches 1 run function say-some:__bs/task/cancel_propagated
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 unless data storage bs:__tasks current.cancel unless data storage bs:__tasks current.cancel_propagated if score #__bs_failed bs.__runtime matches 0 run function say-some:__bs/task/drive
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 run data modify storage bs:__tasks mains.say-some set from storage bs:__tasks current
execute if score #__bs_status bs.__tasks matches 2..3 run function say-some:__bs/task/main_cleanup
