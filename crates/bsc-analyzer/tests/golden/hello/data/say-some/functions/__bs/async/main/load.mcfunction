scoreboard players set #__bs_dest bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].await_dest_slot run execute store result score #__bs_dest bs.__tasks run data get storage bs:__tasks current.frames[0].await_dest_slot
data remove storage bs:__tasks current.frames[0].await_scalar
data remove storage bs:__tasks current.frames[0].await_aggregate
data remove storage bs:__tasks current.frames[0].await_dest_kind
data remove storage bs:__tasks current.frames[0].await_dest_slot
