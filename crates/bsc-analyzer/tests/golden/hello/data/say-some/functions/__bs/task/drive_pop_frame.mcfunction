execute if data storage bs:__tasks current.frames[0].result_scalar run data modify storage bs:__tasks current.frames[1].await_scalar set from storage bs:__tasks current.frames[0].result_scalar
execute if data storage bs:__tasks current.frames[0].result_aggregate run data modify storage bs:__tasks current.frames[1].await_aggregate set from storage bs:__tasks current.frames[0].result_aggregate
execute if data storage bs:__tasks current.frames[0].dest_kind run data modify storage bs:__tasks current.frames[1].await_dest_kind set from storage bs:__tasks current.frames[0].dest_kind
execute if data storage bs:__tasks current.frames[0].dest_slot run data modify storage bs:__tasks current.frames[1].await_dest_slot set from storage bs:__tasks current.frames[0].dest_slot
data remove storage bs:__tasks current.frames[0]
data modify storage bs:__tasks current.action set value 0
function say-some:__bs/task/drive
