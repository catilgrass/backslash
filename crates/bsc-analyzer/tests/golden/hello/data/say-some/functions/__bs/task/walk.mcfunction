scoreboard players set #__bs_shape bs.__tasks 0
execute if data storage bs:__task_work cur.k run execute store result score #__bs_shape bs.__tasks run data get storage bs:__task_work cur.k
execute if data storage bs:__task_work cur run data remove storage bs:__task_work cur
execute if data storage bs:__task_work q[0] run data modify storage bs:__task_work cur set from storage bs:__task_work q[0]
execute if data storage bs:__task_work q[0] run data remove storage bs:__task_work q[0]
execute if data storage bs:__task_work cur run function say-some:__bs/task/walk
