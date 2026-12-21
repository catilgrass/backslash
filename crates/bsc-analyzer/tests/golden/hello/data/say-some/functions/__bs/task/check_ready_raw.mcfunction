function say-some:__bs/task/prepare_segment
scoreboard players set #__bs_ready bs.__tasks 0
execute if data storage bs:__tasks current.cancel run scoreboard players set #__bs_ready bs.__tasks 1
execute if data storage bs:__tasks current.cancel_propagated run scoreboard players set #__bs_ready bs.__tasks 1
execute if score #__bs_ready bs.__tasks matches 0 if data storage bs:__tasks current.frames[0] run function say-some:__bs/task/check_wait
execute if data storage bs:__tasks current.status if score #__bs_failed bs.__runtime matches 1 run data modify storage bs:__tasks current.cancel_propagated set value 1b
execute if data storage bs:__tasks current.status if score #__bs_failed bs.__runtime matches 1 run scoreboard players set #__bs_ready bs.__tasks 1
data remove storage bs:__tasks current.ready
execute if score #__bs_ready bs.__tasks matches 1 run data modify storage bs:__tasks current.ready set value 1b
