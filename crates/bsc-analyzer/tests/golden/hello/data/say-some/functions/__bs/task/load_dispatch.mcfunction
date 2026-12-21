scoreboard players set #__bs_fn bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].fn run execute store result score #__bs_fn bs.__tasks run data get storage bs:__tasks current.frames[0].fn
scoreboard players set #__bs_state bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].state run execute store result score #__bs_state bs.__tasks run data get storage bs:__tasks current.frames[0].state
execute if score #__bs_fn bs.__tasks matches 0 run function say-some:__bs/async/main/load
execute if score #__bs_fn bs.__tasks matches 0 if score #__bs_state bs.__tasks matches 0 run function say-some:__bs/async/main/0
execute if score #__bs_fn bs.__tasks matches 0 if score #__bs_state bs.__tasks matches 1 run function say-some:__bs/async/main/1
