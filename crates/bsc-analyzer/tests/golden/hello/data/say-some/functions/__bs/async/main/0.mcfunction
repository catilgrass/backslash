tellraw @a {"text":"hi"}
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel run function say-some:__bs/task/save_dispatch
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel run function say-some:__bs/task/cancel_current
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute unless score #__bs_status bs.__tasks matches 1 run return 0
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel_propagated run function say-some:__bs/task/save_dispatch
execute if score #__bs_status bs.__tasks matches 1 if data storage bs:__tasks current.cancel_propagated run function say-some:__bs/task/cancel_propagated
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute unless score #__bs_status bs.__tasks matches 1 run return 0
execute store result score #__bs_now bs.__tasks run time query gametime
scoreboard players operation #__bs_due bs.__tasks = #__bs_now bs.__tasks
scoreboard players add #__bs_due bs.__tasks 40
execute store result storage bs:__tasks current.frames[0].due int 1 run scoreboard players get #__bs_due bs.__tasks
data modify storage bs:__tasks current.frames[0].wait_kind set value 1
data remove storage bs:__tasks current.frames[0].wait_site
data remove storage bs:__tasks current.frames[0].wait_handle
data modify storage bs:__tasks current.frames[0].state set value 1
function say-some:__bs/async/main/save
data modify storage bs:__tasks current.action set value 2
