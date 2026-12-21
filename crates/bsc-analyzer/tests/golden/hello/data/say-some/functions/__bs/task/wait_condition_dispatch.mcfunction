scoreboard players set #__bs_fn bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].fn run execute store result score #__bs_fn bs.__tasks run data get storage bs:__tasks current.frames[0].fn
scoreboard players set #__bs_site bs.__tasks 0
execute if data storage bs:__tasks current.frames[0].wait_site run execute store result score #__bs_site bs.__tasks run data get storage bs:__tasks current.frames[0].wait_site
