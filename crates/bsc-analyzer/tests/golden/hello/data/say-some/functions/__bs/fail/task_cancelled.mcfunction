execute if score #__bs_failed bs.__runtime matches 0 run say [bsc] runtime failure: task-cancelled
execute if score #__bs_failed bs.__runtime matches 0 run data modify storage bs:__frames frames set value {}
execute if score #__bs_failed bs.__runtime matches 0 run scoreboard players set #__bs_failed bs.__runtime 1
