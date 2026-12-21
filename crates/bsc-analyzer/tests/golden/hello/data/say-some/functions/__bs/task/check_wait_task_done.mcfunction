execute if data storage bs:__tasks peek.result_scalar run data modify storage bs:__tasks current.frames[0].await_scalar set from storage bs:__tasks peek.result_scalar
execute if data storage bs:__tasks peek.result_aggregate run data modify storage bs:__tasks current.frames[0].await_aggregate set from storage bs:__tasks peek.result_aggregate
scoreboard players set #__bs_shape bs.__tasks 0
execute if data storage bs:__tasks peek.result_shape run execute store result score #__bs_shape bs.__tasks run data get storage bs:__tasks peek.result_shape
execute if score #__bs_shape bs.__tasks matches 1.. run scoreboard players set #__bs_dir bs.__tasks 1
execute if score #__bs_shape bs.__tasks matches 1.. run data remove storage bs:__task_work item
execute if score #__bs_shape bs.__tasks matches 1.. if data storage bs:__tasks current.frames[0].await_scalar run data modify storage bs:__task_work item set from storage bs:__tasks current.frames[0].await_scalar
execute if score #__bs_shape bs.__tasks matches 1.. if data storage bs:__tasks current.frames[0].await_aggregate run data modify storage bs:__task_work item set from storage bs:__tasks current.frames[0].await_aggregate
execute if score #__bs_shape bs.__tasks matches 1.. if data storage bs:__task_work item run function say-some:__bs/task/apply_shape
scoreboard players set #__bs_handle bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].wait_handle run execute store result score #__bs_handle bs.__tasks run data get storage bs:__tasks current.frames[0].wait_handle
execute if data storage bs:__tasks current.frames[0].wait_handle run function say-some:__bs/task/release_handle
data remove storage bs:__tasks current.frames[0].wait_kind
data remove storage bs:__tasks current.frames[0].wait_handle
scoreboard players set #__bs_ready bs.__tasks 1
