function say-some:__bs/fail/task_cancelled
function say-some:__bs/task/release_frames
data remove storage bs:__tasks current.active
data modify storage bs:__tasks current.status set value 3
data modify storage bs:__tasks current.frames set value []
data remove storage bs:__tasks current.result_scalar
data remove storage bs:__tasks current.result_aggregate
data remove storage bs:__tasks current.ready
data remove storage bs:__tasks current.cancel
data remove storage bs:__tasks current.cancel_propagated
data remove storage bs:__tasks current.result_shape
data modify storage bs:__tasks current.action set value 4
