execute if data storage bs:__tasks current.frames[0].result_scalar run data modify storage bs:__tasks current.result_scalar set from storage bs:__tasks current.frames[0].result_scalar
execute if data storage bs:__tasks current.frames[0].result_aggregate run data modify storage bs:__tasks current.result_aggregate set from storage bs:__tasks current.frames[0].result_aggregate
data modify storage bs:__tasks current.frames set value []
data remove storage bs:__tasks current.active
data modify storage bs:__tasks current.status set value 2
data remove storage bs:__tasks current.wait_kind
data modify storage bs:__tasks current.action set value 4
