scoreboard players set #__bs_shape bs.__tasks 0
execute if data storage bs:__task_work drop.result_shape run execute store result score #__bs_shape bs.__tasks run data get storage bs:__task_work drop.result_shape
execute if score #__bs_shape bs.__tasks matches 0 run return 0
data modify storage bs:__task_work saved insert 0 value {}
execute if data storage bs:__task_work cur run data modify storage bs:__task_work saved[0].cur set from storage bs:__task_work cur
execute if data storage bs:__task_work q run data modify storage bs:__task_work saved[0].q set from storage bs:__task_work q
execute store result storage bs:__task_work saved[0].dir int 1 run scoreboard players get #__bs_dir bs.__tasks
execute store result storage bs:__task_work saved[0].dyn int 1 run scoreboard players get #__bs_dyn_slot bs.__tasks
data remove storage bs:__task_work item
scoreboard players set #__bs_dir bs.__tasks 0
execute if data storage bs:__task_work drop.result_scalar run data modify storage bs:__task_work item set from storage bs:__task_work drop.result_scalar
execute if data storage bs:__task_work drop.result_aggregate run data modify storage bs:__task_work item set from storage bs:__task_work drop.result_aggregate
function say-some:__bs/task/apply_shape
data remove storage bs:__task_work cur
execute if data storage bs:__task_work saved[0].cur run data modify storage bs:__task_work cur set from storage bs:__task_work saved[0].cur
data modify storage bs:__task_work q set value []
execute if data storage bs:__task_work saved[0].q run data modify storage bs:__task_work q set from storage bs:__task_work saved[0].q
scoreboard players set #__bs_dir bs.__tasks 0
execute if data storage bs:__task_work saved[0].dir run execute store result score #__bs_dir bs.__tasks run data get storage bs:__task_work saved[0].dir
scoreboard players set #__bs_dyn_slot bs.__tasks 0
execute if data storage bs:__task_work saved[0].dyn run execute store result score #__bs_dyn_slot bs.__tasks run data get storage bs:__task_work saved[0].dyn
data remove storage bs:__task_work saved[0]
