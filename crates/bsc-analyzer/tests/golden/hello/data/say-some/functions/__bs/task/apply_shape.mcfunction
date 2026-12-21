data modify storage bs:__task_work q set value []
data modify storage bs:__task_work cur set value {k:0}
execute store result storage bs:__task_work cur.k int 1 run scoreboard players get #__bs_shape bs.__tasks
data modify storage bs:__task_work cur.v set from storage bs:__task_work item
function say-some:__bs/task/walk
