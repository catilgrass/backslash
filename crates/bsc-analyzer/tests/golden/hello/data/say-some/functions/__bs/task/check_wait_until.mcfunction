scoreboard players set #__bs_fn bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].fn run execute store result score #__bs_fn bs.__tasks run data get storage bs:__tasks current.frames[0].fn
execute if score #__bs_fn bs.__tasks matches 0 run function say-some:__bs/async/main/load
scoreboard players set #__bs_cond bs.__tasks 0
function say-some:__bs/task/wait_condition_dispatch
execute if score #__bs_cond bs.__tasks matches 1 run scoreboard players set #__bs_ready bs.__tasks 1
