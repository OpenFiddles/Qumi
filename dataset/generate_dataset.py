#!/usr/bin/env python3
"""Generate Qumi's starter training dataset — programmatically, no scraping.

Provenance: every line is either (a) written by hand in this file
(definitions, facts, templates), or (b) computed/expanded from those by
deterministic rules (arithmetic, morphology, template variation).
Nothing is scraped, copied from a website, or taken from another dataset.
License: CC0 / public domain for the generated output — Alyshia can train
Qumi on it, share it, or sell a service around it; the code stays public
per the OpenFiddles promise.

Deterministic: same seed -> same files, byte for byte.
Usage: python3 generate_dataset.py [--out data] [--seed 20261226]
"""
import argparse
import hashlib
import json
import math
import os
import random
from fractions import Fraction

# --------------------------------------------------------------------------
# Hand-written core vocabulary: word -> (part of speech, plain definition).
# Definitions written for this dataset in simple English.
# --------------------------------------------------------------------------
VOCAB = {
    "apple": ("noun", "a round fruit that grows on a tree and can be red, green, or yellow"),
    "baby": ("noun", "a very young child who cannot yet walk or talk much"),
    "back": ("noun", "the part of the body behind the chest, or the rear side of something"),
    "ball": ("noun", "a round object used in games, thrown, kicked, or hit"),
    "band": ("noun", "a group of musicians, or a thin strip that holds things together"),
    "bank": ("noun", "a place that keeps money safe, or the land beside a river"),
    "base": ("noun", "the bottom part of something that supports the rest"),
    "bath": ("noun", "washing the body in water, or the tub used for it"),
    "bear": ("noun", "a large strong animal with thick fur that lives in forests"),
    "bed": ("noun", "furniture made for sleeping on"),
    "bell": ("noun", "a hollow metal object that makes a ringing sound when struck"),
    "bird": ("noun", "an animal with feathers, wings, and a beak; most can fly"),
    "birth": ("noun", "the moment a baby or young animal comes into the world"),
    "block": ("noun", "a solid piece of material, or something that stops movement"),
    "blood": ("noun", "the red liquid that carries oxygen around the body"),
    "blue": ("adjective", "the colour of a clear daytime sky"),
    "boat": ("noun", "a small vehicle that travels on water"),
    "body": ("noun", "the whole physical form of a person or animal"),
    "bone": ("noun", "one of the hard pieces that form the skeleton inside the body"),
    "book": ("noun", "pages bound together with writing or pictures to read"),
    "box": ("noun", "a container with flat sides, usually with a lid"),
    "brain": ("noun", "the organ inside the head that thinks, remembers, and controls the body"),
    "bread": ("noun", "food made from flour, water, and yeast, baked in an oven"),
    "bridge": ("noun", "a structure built over a river or road so people can cross"),
    "brother": ("noun", "a boy or man who has the same parents as you"),
    "brown": ("adjective", "the colour of soil, wood, or chocolate"),
    "brush": ("noun", "a tool with bristles used for cleaning, painting, or hair"),
    "build": ("verb", "to make something by putting parts together"),
    "bus": ("noun", "a large vehicle that carries many passengers on roads"),
    "butter": ("noun", "a soft yellow food made from cream, spread on bread"),
    "button": ("noun", "a small disc that fastens clothes, or a knob you press"),
    "cake": ("noun", "a sweet baked food, often for birthdays and celebrations"),
    "call": ("verb", "to shout to get attention, or to phone someone"),
    "camera": ("noun", "a device that takes photographs or records video"),
    "camp": ("noun", "a place where people stay in tents outdoors"),
    "candle": ("noun", "a stick of wax with a wick that burns to give light"),
    "car": ("noun", "a road vehicle with four wheels that carries a few people"),
    "card": ("noun", "stiff paper used for games, messages, or payment"),
    "care": ("verb", "to look after someone or something, or to feel concern"),
    "carry": ("verb", "to hold something and move it from one place to another"),
    "cat": ("noun", "a small furry pet animal that meows and often hunts mice"),
    "catch": ("verb", "to grab something moving, or to capture an animal or person"),
    "chair": ("noun", "a seat with a back, made for one person"),
    "chance": ("noun", "a possibility that something may happen, or an opportunity"),
    "change": ("verb", "to become different, or to make something different"),
    "cheese": ("noun", "a food made from milk, often yellow and firm"),
    "chicken": ("noun", "a farm bird kept for eggs and meat"),
    "child": ("noun", "a young person who is not yet an adult"),
    "city": ("noun", "a large town with many people, buildings, and streets"),
    "class": ("noun", "a group of students learning together, or a lesson"),
    "clean": ("adjective", "not dirty; free from dirt or mess"),
    "climb": ("verb", "to go up something using hands and feet"),
    "clock": ("noun", "a device that shows the time"),
    "cloth": ("noun", "material made by weaving threads, used for clothes"),
    "cloud": ("noun", "white or grey mass of tiny water drops floating in the sky"),
    "coat": ("noun", "warm outer clothing worn over other clothes"),
    "code": ("noun", "instructions written for a computer, or a system of symbols"),
    "cold": ("adjective", "having a low temperature; not warm"),
    "colour": ("noun", "what the eye sees as red, blue, green, and so on"),
    "come": ("verb", "to move toward the speaker or a place"),
    "cook": ("verb", "to prepare food by heating it"),
    "cool": ("adjective", "slightly cold, or calm and impressive"),
    "copy": ("verb", "to make something exactly like another thing"),
    "corn": ("noun", "a tall plant with yellow seeds eaten as food"),
    "corner": ("noun", "the point where two sides or edges meet"),
    "count": ("verb", "to say numbers in order to find how many there are"),
    "country": ("noun", "a nation with its own government, or land away from cities"),
    "cow": ("noun", "a large farm animal kept for milk and meat"),
    "cry": ("verb", "to shed tears because of sadness or pain"),
    "cup": ("noun", "a small container for drinking hot or cold drinks"),
    "cut": ("verb", "to divide something with a sharp tool"),
    "dance": ("verb", "to move the body in rhythm to music"),
    "dark": ("adjective", "with little or no light"),
    "day": ("noun", "the time when the sun is up, or a period of 24 hours"),
    "deep": ("adjective", "going far down from the surface"),
    "desk": ("noun", "a table used for writing, studying, or working"),
    "die": ("verb", "to stop living"),
    "dig": ("verb", "to break up and move earth with a tool or hands"),
    "dinner": ("noun", "the main meal of the day, usually in the evening"),
    "dirty": ("adjective", "covered in dirt; not clean"),
    "doctor": ("noun", "a person trained to treat sick or injured people"),
    "dog": ("noun", "a common pet animal that barks and is known for loyalty"),
    "doll": ("noun", "a toy shaped like a small person"),
    "door": ("noun", "a movable panel that opens and closes an entrance"),
    "down": ("adverb", "toward a lower place or position"),
    "draw": ("verb", "to make a picture with a pen or pencil"),
    "dream": ("noun", "pictures and stories the mind makes while sleeping"),
    "dress": ("noun", "a one-piece garment worn by girls and women"),
    "drink": ("verb", "to take liquid into the mouth and swallow"),
    "drive": ("verb", "to control a vehicle and make it move"),
    "drop": ("verb", "to let something fall, or a small amount of liquid"),
    "dry": ("adjective", "not wet; without water"),
    "duck": ("noun", "a water bird with a flat bill that quacks"),
    "dust": ("noun", "tiny dry particles of dirt that settle on surfaces"),
    "ear": ("noun", "the part of the head used for hearing"),
    "early": ("adjective", "before the usual or expected time"),
    "earth": ("noun", "the planet we live on, or soil and ground"),
    "easy": ("adjective", "not difficult; needing little effort"),
    "eat": ("verb", "to take food into the mouth, chew, and swallow"),
    "egg": ("noun", "an oval object laid by birds, from which young hatch"),
    "eight": ("number", "the number after seven and before nine"),
    "elephant": ("noun", "a very large grey animal with a long trunk and big ears"),
    "empty": ("adjective", "containing nothing"),
    "end": ("noun", "the final part of something, or where it stops"),
    "energy": ("noun", "the power to do work, move, heat, or light things"),
    "engine": ("noun", "a machine that turns fuel or electricity into movement"),
    "enjoy": ("verb", "to take pleasure in something"),
    "enough": ("adjective", "as much as is needed; sufficient"),
    "enter": ("verb", "to go into a place"),
    "equal": ("adjective", "the same in amount, size, or value"),
    "evening": ("noun", "the part of the day between afternoon and night"),
    "every": ("adjective", "each one of a group, without exception"),
    "example": ("noun", "one thing that shows what others of its kind are like"),
    "eye": ("noun", "the part of the body used for seeing"),
    "face": ("noun", "the front of the head, with eyes, nose, and mouth"),
    "fact": ("noun", "something that is true and can be checked"),
    "fall": ("verb", "to drop down toward the ground"),
    "family": ("noun", "parents, children, and relatives who are connected"),
    "farm": ("noun", "land where crops are grown or animals are raised"),
    "fast": ("adjective", "moving quickly; not slow"),
    "fat": ("adjective", "having a lot of flesh; thick or wide"),
    "father": ("noun", "a male parent"),
    "fear": ("noun", "the feeling of being afraid of danger or pain"),
    "feel": ("verb", "to sense by touch, or to experience an emotion"),
    "field": ("noun", "an open area of land, often for crops or sports"),
    "fight": ("verb", "to use force against someone, or to struggle"),
    "fill": ("verb", "to make something full"),
    "film": ("noun", "a movie, or a thin layer covering a surface"),
    "find": ("verb", "to discover something that was lost or hidden"),
    "finger": ("noun", "one of the long thin parts at the end of the hand"),
    "finish": ("verb", "to complete something; to reach the end"),
    "fire": ("noun", "flames and heat from burning, giving light and warmth"),
    "first": ("adjective", "coming before all others in order"),
    "fish": ("noun", "an animal that lives in water and breathes through gills"),
    "five": ("number", "the number after four and before six"),
    "floor": ("noun", "the flat surface you walk on inside a building"),
    "flower": ("noun", "the coloured part of a plant that makes seeds"),
    "fly": ("verb", "to move through the air with wings"),
    "food": ("noun", "anything people or animals eat to live and grow"),
    "foot": ("noun", "the part at the end of the leg that you stand on"),
    "forest": ("noun", "a large area covered with trees"),
    "forget": ("verb", "to fail to remember something"),
    "fork": ("noun", "a tool with prongs used for eating, or a split in a road"),
    "four": ("number", "the number after three and before five"),
    "free": ("adjective", "not controlled by others, or costing nothing"),
    "friend": ("noun", "a person you like, trust, and enjoy being with"),
    "frog": ("noun", "a small jumping animal that lives near water and croaks"),
    "front": ("noun", "the side that faces forward"),
    "fruit": ("noun", "the sweet part of a plant that holds its seeds"),
    "full": ("adjective", "containing as much as possible; not empty"),
    "fun": ("noun", "enjoyment, amusement, and pleasure"),
    "game": ("noun", "an activity with rules played for enjoyment or competition"),
    "garden": ("noun", "land near a house where flowers or vegetables grow"),
    "gate": ("noun", "a movable barrier that opens and closes an entrance in a fence"),
    "girl": ("noun", "a female child or young woman"),
    "give": ("verb", "to hand something to someone so they have it"),
    "glass": ("noun", "a hard clear material used for windows, or a drinking cup"),
    "go": ("verb", "to move from one place to another"),
    "goat": ("noun", "a farm animal with horns that climbs well and gives milk"),
    "gold": ("noun", "a valuable yellow metal used for jewellery and money"),
    "good": ("adjective", "of high quality, pleasant, or morally right"),
    "grass": ("noun", "green plants with narrow leaves covering lawns and fields"),
    "great": ("adjective", "very large, important, or excellent"),
    "green": ("adjective", "the colour of grass and leaves"),
    "ground": ("noun", "the surface of the earth"),
    "group": ("noun", "a number of people or things together"),
    "grow": ("verb", "to become bigger, taller, or older"),
    "guess": ("verb", "to give an answer without being sure"),
    "guitar": ("noun", "a musical instrument with strings played by hand"),
    "gun": ("noun", "a weapon that shoots bullets"),
    "hair": ("noun", "thin strands growing on the head and body"),
    "half": ("noun", "one of two equal parts of something"),
    "hand": ("noun", "the part at the end of the arm with fingers"),
    "happy": ("adjective", "feeling pleasure and contentment"),
    "hard": ("adjective", "firm and solid, or difficult to do"),
    "hat": ("noun", "clothing worn on the head"),
    "hate": ("verb", "to strongly dislike something or someone"),
    "head": ("noun", "the top part of the body containing the brain and face"),
    "health": ("noun", "the state of the body and mind being well"),
    "hear": ("verb", "to sense sound with the ears"),
    "heart": ("noun", "the organ that pumps blood around the body"),
    "heavy": ("adjective", "weighing a lot; hard to lift"),
    "help": ("verb", "to make something easier for someone"),
    "high": ("adjective", "far above the ground, or great in amount"),
    "hill": ("noun", "raised land, smaller than a mountain"),
    "history": ("noun", "the study of past events, or the past itself"),
    "hit": ("verb", "to strike something with force"),
    "hold": ("verb", "to keep something in the hands or arms"),
    "hole": ("noun", "an opening or hollow place in something"),
    "home": ("noun", "the place where a person lives"),
    "hope": ("verb", "to want something good to happen and believe it may"),
    "horse": ("noun", "a large animal people ride, known for speed and strength"),
    "hot": ("adjective", "having a high temperature; very warm"),
    "house": ("noun", "a building where people live"),
    "hundred": ("number", "ten times ten; 100"),
    "hungry": ("adjective", "wanting or needing food"),
    "hunt": ("verb", "to chase and try to catch animals"),
    "hurt": ("verb", "to cause pain or injury, or to feel pain"),
    "ice": ("noun", "water frozen into a solid by cold"),
    "idea": ("noun", "a thought, plan, or suggestion in the mind"),
    "important": ("adjective", "having great value or effect; mattering a lot"),
    "inch": ("noun", "a unit of length, about 2.54 centimetres"),
    "island": ("noun", "land completely surrounded by water"),
    "job": ("noun", "work a person does to earn money"),
    "join": ("verb", "to connect things together, or become a member"),
    "jump": ("verb", "to push off the ground into the air"),
    "keep": ("verb", "to hold onto something and not give it away"),
    "key": ("noun", "a metal tool that locks and unlocks, or a button on a keyboard"),
    "kick": ("verb", "to hit something with the foot"),
    "kid": ("noun", "a child, informally; also a young goat"),
    "kill": ("verb", "to cause the death of a person, animal, or plant"),
    "kind": ("adjective", "friendly and caring toward others; also a type or sort"),
    "king": ("noun", "a male ruler of a country"),
    "kitchen": ("noun", "the room where food is prepared and cooked"),
    "knee": ("noun", "the joint in the middle of the leg"),
    "knife": ("noun", "a tool with a sharp blade for cutting"),
    "know": ("verb", "to have information or understanding in the mind"),
    "lake": ("noun", "a large area of water surrounded by land"),
    "land": ("noun", "the solid ground, or a country or region"),
    "language": ("noun", "words and rules people use to communicate"),
    "large": ("adjective", "big in size or amount"),
    "last": ("adjective", "coming after all others; final"),
    "late": ("adjective", "after the expected time"),
    "laugh": ("verb", "to make sounds of amusement or joy"),
    "learn": ("verb", "to gain knowledge or skill through study or experience"),
    "leave": ("verb", "to go away from a place or person"),
    "left": ("adjective", "the side opposite to right"),
    "leg": ("noun", "the limb used for standing and walking"),
    "letter": ("noun", "a written message, or a symbol of the alphabet"),
    "life": ("noun", "the state of being alive, or a person's whole existence"),
    "light": ("noun", "brightness that makes things visible; also not heavy"),
    "like": ("verb", "to enjoy or be fond of something"),
    "line": ("noun", "a long thin mark, or a row of people or things"),
    "lion": ("noun", "a large wild cat known as a powerful hunter"),
    "list": ("noun", "names or items written one after another"),
    "listen": ("verb", "to pay attention to sound"),
    "little": ("adjective", "small in size or amount"),
    "live": ("verb", "to be alive, or to have your home somewhere"),
    "long": ("adjective", "measuring a great distance from end to end"),
    "look": ("verb", "to direct the eyes toward something"),
    "lose": ("verb", "to no longer have something, or to fail to win"),
    "loud": ("adjective", "making a lot of noise; not quiet"),
    "love": ("verb", "to care deeply for someone or something"),
    "low": ("adjective", "not high; near the ground"),
    "machine": ("noun", "a device with parts that does work or a task"),
    "make": ("verb", "to create or produce something"),
    "man": ("noun", "an adult male person"),
    "many": ("adjective", "a large number of"),
    "map": ("noun", "a drawing that shows places and how to get there"),
    "mark": ("noun", "a visible spot or sign, or a score on a test"),
    "market": ("noun", "a place where people buy and sell goods"),
    "match": ("noun", "a game or contest, or a stick that lights fire"),
    "matter": ("noun", "physical substance, or something important"),
    "meal": ("noun", "food eaten at one time, like breakfast or dinner"),
    "mean": ("verb", "to have a particular meaning or intention"),
    "measure": ("verb", "to find the size, amount, or degree of something"),
    "meat": ("noun", "the flesh of animals eaten as food"),
    "meet": ("verb", "to come together with someone"),
    "milk": ("noun", "the white liquid from cows and other mammals, drunk as food"),
    "mind": ("noun", "the part of a person that thinks, feels, and remembers"),
    "minute": ("noun", "a unit of time equal to sixty seconds"),
    "miss": ("verb", "to fail to hit or catch, or to feel sad without someone"),
    "mistake": ("noun", "an error; something done wrongly"),
    "money": ("noun", "coins and notes used to buy things"),
    "monkey": ("noun", "a playful animal with a long tail that climbs trees"),
    "month": ("noun", "one of the twelve parts of a year"),
    "moon": ("noun", "the natural satellite that orbits the Earth and shines at night"),
    "morning": ("noun", "the early part of the day, before noon"),
    "mother": ("noun", "a female parent"),
    "mountain": ("noun", "a very high area of land, taller than a hill"),
    "mouse": ("noun", "a small rodent with a long tail; also a computer pointer device"),
    "mouth": ("noun", "the opening in the face used for eating and speaking"),
    "move": ("verb", "to change position or place"),
    "much": ("adjective", "a large amount of"),
    "music": ("noun", "sounds arranged in rhythm and melody for listening"),
    "name": ("noun", "the word used to identify a person, place, or thing"),
    "near": ("adjective", "close in distance or time"),
    "neck": ("noun", "the part connecting the head to the body"),
    "need": ("verb", "to require something because it is necessary"),
    "never": ("adverb", "at no time; not ever"),
    "new": ("adjective", "recently made or discovered; not old"),
    "night": ("noun", "the dark part of the day when the sun is down"),
    "nine": ("number", "the number after eight and before ten"),
    "noise": ("noun", "sound, especially loud or unpleasant sound"),
    "nose": ("noun", "the part of the face used for smelling and breathing"),
    "note": ("noun", "a short written record, or a musical sound"),
    "nothing": ("pronoun", "not anything; no thing"),
    "notice": ("verb", "to see or become aware of something"),
    "now": ("adverb", "at the present time"),
    "number": ("noun", "a word or symbol that represents an amount, like 3 or ten"),
    "nurse": ("noun", "a person trained to care for sick people"),
    "ocean": ("noun", "a very large area of salt water covering much of Earth"),
    "often": ("adverb", "many times; frequently"),
    "oil": ("noun", "a thick liquid from plants, animals, or underground, used as fuel or food"),
    "old": ("adjective", "having lived or existed for a long time"),
    "once": ("adverb", "one time only, or at some time in the past"),
    "one": ("number", "the first counting number; a single thing"),
    "only": ("adjective", "just one; nothing else"),
    "open": ("verb", "to move a door or lid so there is a gap, or not closed"),
    "orange": ("noun", "a round citrus fruit, or the colour between red and yellow"),
    "order": ("noun", "an arrangement in sequence, or a request for goods"),
    "other": ("adjective", "different from the one already mentioned"),
    "outside": ("adverb", "not inside a building or container"),
    "own": ("verb", "to have something as your property"),
    "page": ("noun", "one side of a sheet of paper in a book"),
    "pain": ("noun", "an unpleasant feeling in the body from injury or illness"),
    "paint": ("verb", "to cover a surface with colour, or make art with colour"),
    "paper": ("noun", "thin material made from wood pulp used for writing"),
    "parent": ("noun", "a mother or father"),
    "park": ("noun", "public land with grass and trees for recreation"),
    "part": ("noun", "a piece or portion of a whole"),
    "party": ("noun", "a social gathering for celebration, or a political group"),
    "pass": ("verb", "to go by, to hand over, or to succeed in a test"),
    "past": ("noun", "time that has already happened"),
    "path": ("noun", "a track or way for walking, or a route"),
    "pay": ("verb", "to give money for goods or work"),
    "people": ("noun", "human beings in general, or a group of persons"),
    "person": ("noun", "a single human being"),
    "phone": ("noun", "a device for talking to people far away"),
    "photo": ("noun", "a picture taken with a camera"),
    "piano": ("noun", "a large musical instrument with black and white keys"),
    "pick": ("verb", "to choose, or to take hold and lift"),
    "picture": ("noun", "a drawing, painting, or photograph"),
    "piece": ("noun", "a part of something larger"),
    "pig": ("noun", "a farm animal with a snout, kept for meat"),
    "place": ("noun", "a particular position or area"),
    "plan": ("noun", "a set of steps decided in advance to reach a goal"),
    "plane": ("noun", "an aircraft with wings that flies through the air"),
    "plant": ("noun", "a living thing that grows in soil and makes food from sunlight"),
    "play": ("verb", "to take part in games or fun activities"),
    "please": ("adverb", "a polite word used when asking for something"),
    "point": ("noun", "a sharp end, a dot, or the main idea"),
    "poor": ("adjective", "having little money, or of low quality"),
    "popular": ("adjective", "liked by many people"),
    "possible": ("adjective", "able to happen or be done"),
    "potato": ("noun", "a round vegetable that grows underground"),
    "power": ("noun", "strength, energy, or the ability to control"),
    "practice": ("verb", "to do something repeatedly to get better at it"),
    "present": ("noun", "a gift, or the current time; also being here"),
    "pretty": ("adjective", "attractive and pleasing to look at"),
    "price": ("noun", "the amount of money needed to buy something"),
    "problem": ("noun", "a difficulty that needs to be solved"),
    "produce": ("verb", "to make or grow something"),
    "promise": ("verb", "to say you will definitely do something"),
    "protect": ("verb", "to keep someone or something safe from harm"),
    "proud": ("adjective", "feeling pleased about an achievement"),
    "pull": ("verb", "to move something toward you with force"),
    "push": ("verb", "to move something away from you with force"),
    "put": ("verb", "to place something in a position"),
    "queen": ("noun", "a female ruler of a country, or a king's wife"),
    "question": ("noun", "a sentence that asks for information"),
    "quick": ("adjective", "done in a short time; fast"),
    "quiet": ("adjective", "making little or no noise"),
    "rabbit": ("noun", "a small animal with long ears that hops"),
    "rain": ("noun", "water falling in drops from clouds"),
    "raise": ("verb", "to lift something up, or to bring up a child"),
    "reach": ("verb", "to arrive at a place, or stretch out to touch"),
    "read": ("verb", "to look at written words and understand them"),
    "ready": ("adjective", "prepared and able to start"),
    "real": ("adjective", "actually existing; not imagined or fake"),
    "reason": ("noun", "why something happens or is done"),
    "receive": ("verb", "to get something that is given or sent"),
    "record": ("noun", "information kept for the future, or the best result ever"),
    "red": ("adjective", "the colour of blood and ripe strawberries"),
    "remember": ("verb", "to keep something in the mind and recall it"),
    "repeat": ("verb", "to say or do something again"),
    "rest": ("verb", "to relax or sleep to regain strength"),
    "rice": ("noun", "small white or brown grains from a plant, eaten cooked"),
    "rich": ("adjective", "having a lot of money or valuable things"),
    "ride": ("verb", "to travel on a horse, bicycle, or in a vehicle"),
    "right": ("adjective", "correct, or the side opposite to left"),
    "ring": ("noun", "a circle of metal worn on a finger, or a bell sound"),
    "river": ("noun", "a large natural stream of water flowing to the sea"),
    "road": ("noun", "a wide path with a hard surface for vehicles"),
    "rock": ("noun", "hard stone, or music with guitars and drums"),
    "room": ("noun", "a part of a building with walls, or space available"),
    "rope": ("noun", "thick strong cord made of twisted strands"),
    "rose": ("noun", "a flower with soft petals and thorns, often red or pink"),
    "round": ("adjective", "shaped like a circle or ball"),
    "run": ("verb", "to move fast on foot, faster than walking"),
    "sad": ("adjective", "feeling unhappy or sorrowful"),
    "safe": ("adjective", "not in danger; protected from harm"),
    "salt": ("noun", "a white substance used to flavour food"),
    "same": ("adjective", "exactly alike; not different"),
    "sand": ("noun", "tiny grains of rock found on beaches and in deserts"),
    "save": ("verb", "to keep money for later, or rescue from danger"),
    "say": ("verb", "to speak words"),
    "school": ("noun", "a place where children learn from teachers"),
    "science": ("noun", "the study of the natural world through observation and experiments"),
    "sea": ("noun", "a large area of salt water, smaller than an ocean"),
    "season": ("noun", "one of the four parts of the year: spring, summer, autumn, winter"),
    "seat": ("noun", "something made for sitting on"),
    "second": ("noun", "a unit of time, sixty in a minute; also next after first"),
    "secret": ("noun", "something kept hidden from others"),
    "see": ("verb", "to sense with the eyes"),
    "seed": ("noun", "the small part of a plant from which a new plant grows"),
    "sell": ("verb", "to give something in exchange for money"),
    "send": ("verb", "to cause something to go to another place or person"),
    "sentence": ("noun", "a group of words that expresses a complete thought"),
    "seven": ("number", "the number after six and before eight"),
    "shake": ("verb", "to move quickly back and forth"),
    "shape": ("noun", "the form of something, like round, square, or triangle"),
    "share": ("verb", "to divide something among people or let others use it"),
    "sheep": ("noun", "a farm animal with thick wool, kept for wool and meat"),
    "shell": ("noun", "the hard outer covering of an egg, nut, or sea animal"),
    "ship": ("noun", "a large boat that travels on the sea"),
    "shoe": ("noun", "covering for the foot, worn for walking"),
    "shop": ("noun", "a building or place where goods are sold"),
    "short": ("adjective", "not long in length or height"),
    "shout": ("verb", "to speak very loudly"),
    "show": ("verb", "to let someone see something, or a performance"),
    "shut": ("verb", "to close something"),
    "sick": ("adjective", "ill; not well in body"),
    "side": ("noun", "one of the surfaces or edges of something"),
    "sight": ("noun", "the ability to see, or something that is seen"),
    "sign": ("noun", "a mark or notice that gives information"),
    "silver": ("noun", "a shiny grey-white precious metal"),
    "simple": ("adjective", "easy to understand or do; not complicated"),
    "sing": ("verb", "to make musical sounds with the voice"),
    "sister": ("noun", "a girl or woman who has the same parents as you"),
    "sit": ("verb", "to rest on a chair or the ground with the body upright"),
    "six": ("number", "the number after five and before seven"),
    "size": ("noun", "how big or small something is"),
    "skin": ("noun", "the outer covering of the body"),
    "sky": ("noun", "the space above the earth where clouds and birds are"),
    "sleep": ("verb", "to rest with eyes closed, unaware of surroundings"),
    "slow": ("adjective", "moving at a low speed; not fast"),
    "small": ("adjective", "little in size or amount"),
    "smell": ("verb", "to sense odours with the nose"),
    "smile": ("verb", "to turn up the corners of the mouth showing happiness"),
    "snake": ("noun", "a long legless reptile that slithers"),
    "snow": ("noun", "soft white ice crystals falling from the sky in cold weather"),
    "soap": ("noun", "a substance used with water for washing"),
    "soft": ("adjective", "not hard; gentle to touch"),
    "soldier": ("noun", "a person who serves in an army"),
    "song": ("noun", "words set to music and sung"),
    "soon": ("adverb", "in a short time from now"),
    "sound": ("noun", "something heard, vibrations travelling through air"),
    "soup": ("noun", "liquid food made by boiling ingredients in water"),
    "south": ("noun", "the direction toward the bottom of a map, opposite north"),
    "space": ("noun", "the area beyond Earth's atmosphere, or empty room"),
    "speak": ("verb", "to say words aloud; to talk"),
    "special": ("adjective", "different from usual in a good or important way"),
    "speed": ("noun", "how fast something moves"),
    "spell": ("verb", "to write or say the letters of a word in order"),
    "spend": ("verb", "to use money, or to pass time doing something"),
    "spoon": ("noun", "a tool with a small bowl on a handle for eating liquids"),
    "sport": ("noun", "physical activity and games with rules, like football"),
    "spring": ("noun", "the season after winter when plants grow; also a coil or water source"),
    "square": ("noun", "a shape with four equal sides and four right angles"),
    "stand": ("verb", "to be upright on the feet"),
    "star": ("noun", "a distant ball of burning gas seen as a point of light at night"),
    "start": ("verb", "to begin something"),
    "station": ("noun", "a place where trains or buses stop for passengers"),
    "stay": ("verb", "to remain in a place and not leave"),
    "step": ("noun", "a movement of the foot when walking, or a stage in a process"),
    "stick": ("noun", "a thin piece of wood, or to attach with glue"),
    "still": ("adverb", "continuing until now, or not moving"),
    "stone": ("noun", "a small piece of rock"),
    "stop": ("verb", "to cease moving or doing something"),
    "store": ("noun", "a shop, or a supply kept for future use"),
    "storm": ("noun", "violent weather with strong wind and rain"),
    "story": ("noun", "a tale of real or imagined events"),
    "straight": ("adjective", "not bent or curved; in a direct line"),
    "strange": ("adjective", "unusual or unfamiliar"),
    "street": ("noun", "a road in a town with buildings on the sides"),
    "strong": ("adjective", "having great physical power or force"),
    "student": ("noun", "a person who is learning at a school or college"),
    "study": ("verb", "to learn about a subject by reading and practice"),
    "sugar": ("noun", "a sweet white substance used in food and drinks"),
    "summer": ("noun", "the warmest season of the year"),
    "sun": ("noun", "the star at the centre of our solar system giving light and heat"),
    "supper": ("noun", "a light evening meal"),
    "sure": ("adjective", "certain; having no doubt"),
    "surprise": ("noun", "something unexpected that causes amazement"),
    "sweet": ("adjective", "tasting like sugar or honey"),
    "swim": ("verb", "to move through water using arms and legs"),
    "table": ("noun", "furniture with a flat top and legs, used for eating or working"),
    "tail": ("noun", "the part at the back of an animal's body"),
    "take": ("verb", "to get hold of something, or to carry it away"),
    "talk": ("verb", "to speak with someone; to have a conversation"),
    "tall": ("adjective", "having great height"),
    "taste": ("verb", "to sense flavour with the tongue"),
    "teach": ("verb", "to help someone learn by explaining and showing"),
    "teacher": ("noun", "a person whose job is to help students learn"),
    "team": ("noun", "a group working or playing together"),
    "tell": ("verb", "to give information to someone in words"),
    "ten": ("number", "the number after nine; both hands' fingers"),
    "test": ("noun", "questions or tasks to check knowledge or quality"),
    "thank": ("verb", "to express gratitude to someone"),
    "thing": ("noun", "an object, or any matter or idea"),
    "think": ("verb", "to use the mind to consider ideas"),
    "third": ("adjective", "coming after second in order"),
    "thousand": ("number", "ten hundreds; 1000"),
    "three": ("number", "the number after two and before four"),
    "throw": ("verb", "to send something through the air with the hand"),
    "ticket": ("noun", "paper or digital proof you paid to enter or travel"),
    "tie": ("verb", "to fasten with string or rope; also a neck garment"),
    "time": ("noun", "the passing of moments, measured in seconds, hours, years"),
    "tired": ("adjective", "needing rest or sleep"),
    "today": ("noun", "this present day"),
    "together": ("adverb", "with each other, in one group or place"),
    "tomorrow": ("noun", "the day after today"),
    "tongue": ("noun", "the movable part in the mouth used for taste and speech"),
    "tonight": ("noun", "the night of this present day"),
    "tool": ("noun", "an object used to do a particular job, like a hammer"),
    "tooth": ("noun", "one of the hard white structures in the mouth for biting"),
    "top": ("noun", "the highest part of something"),
    "touch": ("verb", "to put a hand or finger on something"),
    "town": ("noun", "a place with houses and shops, smaller than a city"),
    "toy": ("noun", "an object made for children to play with"),
    "train": ("noun", "a vehicle of connected cars travelling on rails; also to practise"),
    "travel": ("verb", "to go from one place to another, often far"),
    "tree": ("noun", "a tall plant with a wooden trunk, branches, and leaves"),
    "trip": ("noun", "a journey to a place and back"),
    "trouble": ("noun", "problems or difficulty"),
    "truck": ("noun", "a large vehicle for carrying goods by road"),
    "true": ("adjective", "correct and in accordance with fact"),
    "try": ("verb", "to attempt to do something"),
    "turn": ("verb", "to move around, or change direction"),
    "two": ("number", "the number after one and before three"),
    "type": ("noun", "a kind or category of thing"),
    "uncle": ("noun", "the brother of your mother or father"),
    "under": ("preposition", "below something; beneath"),
    "understand": ("verb", "to know the meaning of something"),
    "until": ("preposition", "up to a particular time"),
    "up": ("adverb", "toward a higher place or position"),
    "use": ("verb", "to employ something for a purpose"),
    "usual": ("adjective", "normal; happening most of the time"),
    "valley": ("noun", "low land between hills or mountains, often with a river"),
    "village": ("noun", "a small community in the countryside"),
    "visit": ("verb", "to go and spend time with a person or place"),
    "voice": ("noun", "the sound a person makes when speaking or singing"),
    "wait": ("verb", "to stay in place until something happens"),
    "wake": ("verb", "to stop sleeping, or cause someone to stop sleeping"),
    "walk": ("verb", "to move on foot at a moderate speed"),
    "wall": ("noun", "a vertical structure forming the side of a building or room"),
    "want": ("verb", "to wish for something"),
    "war": ("noun", "armed fighting between countries or groups"),
    "warm": ("adjective", "slightly hot; comfortably heated"),
    "wash": ("verb", "to clean with water and usually soap"),
    "watch": ("verb", "to look at something for a time; also a small clock worn on the wrist"),
    "water": ("noun", "the clear liquid in rivers, rain, and seas, essential for life"),
    "wave": ("noun", "a moving ridge of water, or a hand gesture of greeting"),
    "way": ("noun", "a method of doing something, or a path or direction"),
    "weak": ("adjective", "not strong; lacking power"),
    "wear": ("verb", "to have clothes on the body"),
    "weather": ("noun", "the state of the air outside: sun, rain, wind, temperature"),
    "week": ("noun", "a period of seven days"),
    "weight": ("noun", "how heavy something is"),
    "welcome": ("verb", "to greet someone warmly when they arrive"),
    "well": ("adverb", "in a good way; also a hole dug for water"),
    "west": ("noun", "the direction where the sun sets, opposite east"),
    "wet": ("adjective", "covered in water or liquid; not dry"),
    "wheel": ("noun", "a round object that turns to help vehicles move"),
    "while": ("conjunction", "during the time that something happens"),
    "whisper": ("verb", "to speak very quietly so only nearby people hear"),
    "white": ("adjective", "the colour of snow and milk"),
    "wide": ("adjective", "measuring a lot from side to side"),
    "wife": ("noun", "a married woman, in relation to her spouse"),
    "wild": ("adjective", "living in nature, not tamed by people"),
    "win": ("verb", "to be the best or first in a competition"),
    "wind": ("noun", "air moving naturally outdoors"),
    "window": ("noun", "an opening in a wall with glass that lets in light"),
    "winter": ("noun", "the coldest season of the year"),
    "wire": ("noun", "thin metal thread used for electricity or fences"),
    "wise": ("adjective", "having good judgement from knowledge and experience"),
    "wish": ("verb", "to want something that may not happen"),
    "woman": ("noun", "an adult female person"),
    "wonder": ("verb", "to think about something with curiosity"),
    "wood": ("noun", "the hard material from trees used for building and fuel"),
    "word": ("noun", "a unit of language with meaning, spoken or written"),
    "work": ("verb", "to do a job or task, or function correctly"),
    "world": ("noun", "the earth and all life on it"),
    "worry": ("verb", "to feel anxious about problems"),
    "write": ("verb", "to make letters or words on paper or a screen"),
    "wrong": ("adjective", "not correct, or morally bad"),
    "yard": ("noun", "an area of ground near a house, or a unit of length"),
    "year": ("noun", "a period of twelve months, about 365 days"),
    "yellow": ("adjective", "the colour of lemons and ripe bananas"),
    "yesterday": ("noun", "the day before today"),
    "young": ("adjective", "in an early stage of life; not old"),
    "zero": ("number", "nothing; the number 0"),
    "zoo": ("noun", "a place where wild animals are kept for people to see"),
}

ANTONYMS = [
    ("hot", "cold"), ("big", "small"), ("fast", "slow"), ("happy", "sad"),
    ("good", "bad"), ("up", "down"), ("day", "night"), ("old", "young"),
    ("new", "old"), ("open", "shut"), ("hard", "soft"), ("heavy", "light"),
    ("loud", "quiet"), ("wet", "dry"), ("clean", "dirty"), ("full", "empty"),
    ("high", "low"), ("near", "far"), ("early", "late"), ("easy", "hard"),
    ("strong", "weak"), ("rich", "poor"), ("right", "wrong"), ("true", "false"),
    ("love", "hate"), ("win", "lose"), ("start", "stop"), ("come", "go"),
    ("give", "take"), ("push", "pull"), ("laugh", "cry"), ("wake", "sleep"),
    ("remember", "forget"), ("buy", "sell"), ("send", "receive"),
    ("ask", "answer"), ("before", "after"), ("first", "last"),
    ("inside", "outside"), ("above", "below"), ("more", "less"),
    ("always", "never"), ("everyone", "nobody"), ("everything", "nothing"),
    ("wide", "narrow"), ("deep", "shallow"), ("bright", "dark"),
    ("brave", "afraid"), ("kind", "cruel"), ("safe", "dangerous"),
    ("hungry", "full"), ("awake", "asleep"), ("alive", "dead"),
    ("long", "short"), ("tall", "short"), ("warm", "cool"),
]

# (question, answer, category) — general knowledge written for this dataset.
FACTS = [
    ("What planet do we live on?", "Earth", "science"),
    ("What star is at the centre of our solar system?", "The Sun", "science"),
    ("What do plants use sunlight, water, and air to make?", "Food (sugar), through photosynthesis", "science"),
    ("What gas do people need to breathe to live?", "Oxygen", "science"),
    ("What gas do plants take in from the air?", "Carbon dioxide", "science"),
    ("At what temperature does water freeze in Celsius?", "0 degrees Celsius", "science"),
    ("At what temperature does water boil at sea level in Celsius?", "100 degrees Celsius", "science"),
    ("What force pulls objects toward the Earth?", "Gravity", "science"),
    ("How many legs does a spider have?", "Eight", "science"),
    ("How many days are in a leap year?", "366 days", "science"),
    ("How many months are in a year?", "Twelve", "science"),
    ("How many hours are in a day?", "24 hours", "science"),
    ("How many minutes are in an hour?", "60 minutes", "science"),
    ("How many seconds are in a minute?", "60 seconds", "science"),
    ("What is the closest star to Earth?", "The Sun", "science"),
    ("What do bees make from nectar?", "Honey", "science"),
    ("What do caterpillars turn into?", "Butterflies or moths", "science"),
    ("What is the largest planet in our solar system?", "Jupiter", "science"),
    ("What is the smallest planet in our solar system?", "Mercury", "science"),
    ("Which planet is known as the Red Planet?", "Mars", "science"),
    ("What orbits the Earth and shines at night?", "The Moon", "science"),
    ("What causes the seasons on Earth?", "The tilt of Earth's axis as it orbits the Sun", "science"),
    ("What is H2O?", "Water: two hydrogen atoms and one oxygen atom", "science"),
    ("What part of the cell contains DNA in animals and plants?", "The nucleus", "science"),
    ("What organ pumps blood around the human body?", "The heart", "science"),
    ("What organ do people use to breathe?", "The lungs", "science"),
    ("How many bones are in the adult human body, roughly?", "About 206 bones", "science"),
    ("What is the largest organ of the human body?", "The skin", "science"),
    ("What do herbivores eat?", "Plants", "science"),
    ("What do carnivores eat?", "Meat (other animals)", "science"),
    ("What is a baby frog called?", "A tadpole", "science"),
    ("What is a baby dog called?", "A puppy", "science"),
    ("What is a baby cat called?", "A kitten", "science"),
    ("What is the fastest land animal?", "The cheetah", "science"),
    ("What is the largest land animal?", "The African elephant", "science"),
    ("What is the largest animal in the world?", "The blue whale", "science"),
    ("Which bird cannot fly but swims in cold seas?", "The penguin", "science"),
    ("What is the main source of energy for Earth?", "The Sun", "science"),
    ("What do we call water vapour cooling into clouds?", "Condensation", "science"),
    ("What is electricity measured in for current?", "Amperes (amps)", "science"),
    ("What unit measures temperature in most of the world?", "Degrees Celsius", "science"),
    ("How many continents are there on Earth?", "Seven", "geography"),
    ("What is the largest continent?", "Asia", "geography"),
    ("What is the largest ocean?", "The Pacific Ocean", "geography"),
    ("What is the longest river in the world?", "The Nile (about 6,650 km)", "geography"),
    ("What is the tallest mountain on Earth?", "Mount Everest", "geography"),
    ("What is the capital of France?", "Paris", "geography"),
    ("What is the capital of Japan?", "Tokyo", "geography"),
    ("What is the capital of the United Kingdom?", "London", "geography"),
    ("What is the capital of Canada?", "Ottawa", "geography"),
    ("What is the capital of Australia?", "Canberra", "geography"),
    ("What is the capital of Brazil?", "Brasilia", "geography"),
    ("What is the capital of Egypt?", "Cairo", "geography"),
    ("What is the capital of India?", "New Delhi", "geography"),
    ("What is the capital of China?", "Beijing", "geography"),
    ("What is the capital of Mexico?", "Mexico City", "geography"),
    ("What is the capital of Spain?", "Madrid", "geography"),
    ("What is the capital of Italy?", "Rome", "geography"),
    ("What is the capital of Germany?", "Berlin", "geography"),
    ("What is the capital of Russia?", "Moscow", "geography"),
    ("What is the capital of South Korea?", "Seoul", "geography"),
    ("Which country has the largest population?", "India (passed China in 2023)", "geography"),
    ("Which is the largest country by area?", "Russia", "geography"),
    ("Which desert is the largest hot desert?", "The Sahara", "geography"),
    ("Which river flows through Egypt?", "The Nile", "geography"),
    ("Which ocean is between America and Europe?", "The Atlantic Ocean", "geography"),
    ("What is the smallest continent?", "Australia (Oceania region)", "geography"),
    ("On which continent is Egypt?", "Africa", "geography"),
    ("On which continent is Brazil?", "South America", "geography"),
    ("What is the capital of the United States?", "Washington, D.C.", "geography"),
    ("Which US state is the largest by area?", "Alaska", "geography"),
    ("Which Great Lake is the largest?", "Lake Superior", "geography"),
    ("What line divides Earth into northern and southern halves?", "The equator", "geography"),
    ("What do we call a map of the whole Earth shaped like a ball?", "A globe", "geography"),
    ("Who wrote the plays Romeo and Juliet and Hamlet?", "William Shakespeare", "history"),
    ("In what year did humans first land on the Moon?", "1969", "history"),
    ("Who was the first person to walk on the Moon?", "Neil Armstrong", "history"),
    ("Which ancient civilisation built the pyramids of Giza?", "The ancient Egyptians", "history"),
    ("Which empire built the Colosseum in Rome?", "The Roman Empire", "history"),
    ("Who painted the Mona Lisa?", "Leonardo da Vinci", "history"),
    ("Who developed the theory of evolution by natural selection?", "Charles Darwin", "history"),
    ("Who formulated the laws of motion and universal gravitation?", "Isaac Newton", "history"),
    ("Who developed the theory of relativity?", "Albert Einstein", "history"),
    ("In what year did World War II end?", "1945", "history"),
    ("In what year did World War I begin?", "1914", "history"),
    ("Which country built the Great Wall?", "China", "history"),
    ("Who was the first President of the United States?", "George Washington", "history"),
    ("What ancient writing system used picture symbols in Egypt?", "Hieroglyphs", "history"),
    ("Which ship sank in 1912 after hitting an iceberg?", "The Titanic", "history"),
    ("Who invented the practical telephone?", "Alexander Graham Bell (patented 1876)", "history"),
    ("Who is credited with inventing the World Wide Web?", "Tim Berners-Lee", "history"),
    ("What year was the first programmable computer concept described by Ada Lovelace's notes?", "1843 (notes on the Analytical Engine)", "history"),
    ("Which language has the most native speakers?", "Mandarin Chinese", "language"),
    ("How many letters are in the English alphabet?", "26 letters", "language"),
    ("What do we call words that mean the opposite?", "Antonyms", "language"),
    ("What do we call words with similar meanings?", "Synonyms", "language"),
    ("What punctuation ends a question?", "A question mark", "language"),
    ("What part of speech names a person, place, or thing?", "A noun", "language"),
    ("What part of speech shows action?", "A verb", "language"),
    ("What part of speech describes a noun?", "An adjective", "language"),
    ("What is a group of words expressing a complete thought called?", "A sentence", "language"),
    ("How many sides does a triangle have?", "Three", "math-facts"),
    ("How many sides does a square have?", "Four", "math-facts"),
    ("How many sides does a hexagon have?", "Six", "math-facts"),
    ("How many degrees are in a right angle?", "90 degrees", "math-facts"),
    ("How many degrees are in a full circle?", "360 degrees", "math-facts"),
    ("What is the value of pi, roughly?", "About 3.14159", "math-facts"),
    ("What do we call a number that is only divisible by 1 and itself?", "A prime number", "math-facts"),
    ("What is the smallest prime number?", "2", "math-facts"),
    ("What number is neither positive nor negative?", "Zero", "math-facts"),
    ("What instrument measures temperature?", "A thermometer", "science"),
    ("What do magnets attract?", "Iron, nickel, cobalt and some alloys", "science"),
    ("What state of matter has a fixed shape and volume?", "A solid", "science"),
    ("What state of matter takes the shape of its container but keeps its volume?", "A liquid", "science"),
    ("What state of matter expands to fill its container?", "A gas", "science"),
    ("How long does Earth take to orbit the Sun?", "About 365.25 days (one year)", "science"),
    ("How long does the Moon take to orbit Earth?", "About 27.3 days", "science"),
    ("What causes day and night?", "Earth rotating on its axis", "science"),
    ("What colour do you get mixing blue and yellow paint?", "Green", "art"),
    ("What colour do you get mixing red and white paint?", "Pink", "art"),
    ("How many notes are in a musical octave (white keys)?", "Eight (do to do)", "music"),
    ("How many strings does a standard guitar have?", "Six", "music"),
    ("How many keys does a standard piano have?", "88 keys", "music"),
    ("What instrument family does the violin belong to?", "Strings", "music"),
    ("In computing, what does CPU stand for?", "Central Processing Unit", "computing"),
    ("In computing, what does RAM stand for?", "Random Access Memory", "computing"),
    ("How many bits are in a byte?", "Eight bits", "computing"),
    ("What number system do computers use at the lowest level?", "Binary (base 2)", "computing"),
    ("What does a compiler do?", "Translates source code into machine code or another language", "computing"),
    ("What is an algorithm?", "A step-by-step set of instructions to solve a problem", "computing"),
    ("What does HTML stand for?", "HyperText Markup Language", "computing"),
    ("What is open-source software?", "Software whose source code is public and can be used, studied, and modified under its licence", "computing"),
    ("What is the brain of a computer called?", "The CPU (central processing unit)", "computing"),
    ("What device stores files long-term in a computer?", "A hard drive or solid-state drive (SSD)", "computing"),
]

NAMES = ["Alyshia", "Maya", "Jordan", "Sam", "Riley", "Alex", "Taylor", "Jamie",
         "Casey", "Robin", "Priya", "Kenji", "Fatima", "Diego", "Nora", "Leo"]
PLACES = ["the park", "school", "the library", "home", "the garden", "the beach",
          "the market", "the forest", "the city", "the farm", "the river", "the hill"]
OBJECTS = ["a book", "an apple", "a ball", "a pencil", "a cup", "a hat", "a key",
           "a box", "a toy", "a letter", "a cake", "a guitar", "a photo", "a map"]
ACTIVITIES = ["reading", "drawing", "singing", "dancing", "cooking", "gardening",
              "coding", "swimming", "running", "painting", "building", "learning"]
FEELINGS = ["happy", "calm", "tired", "excited", "curious", "proud", "hopeful",
            "a little sad", "brave", "peaceful", "thankful", "focused"]


def rec(kind, inp, out, weight=1.0):
    return {"type": kind, "input": inp, "output": out, "weight": weight}


# ------------------------------------------------------------- english
def plural(word):
    if word.endswith(("s", "x", "z", "ch", "sh")):
        return word + "es"
    if word.endswith("y") and word[-2] not in "aeiou":
        return word[:-1] + "ies"
    if word.endswith("fe"):
        return word[:-2] + "ves"
    return word + "s"


def gen_english(rng):
    rows = []
    for word, (pos, definition) in sorted(VOCAB.items()):
        rows.append(rec("definition", f"What does '{word}' mean?",
                        f"'{word}' is a {pos}: {definition}.", 2.0))
        rows.append(rec("definition", f"Define {word}.",
                        f"{word.capitalize()} ({pos}): {definition}.", 1.5))
        rows.append(rec("definition", f"Is '{word}' a noun, verb, or adjective?",
                        f"'{word}' is mainly a {pos}.", 1.0))
        rows.append(rec("sentence", f"Use '{word}' in a sentence.",
                        f"Here is an example: the word '{word}' means {definition}.", 0.7))
        if pos == "noun":
            rows.append(rec("morphology", f"What is the plural of '{word}'?",
                            f"The plural of '{word}' is '{plural(word)}'.", 1.0))
            rows.append(rec("morphology", f"Say '{word}' as more than one.",
                            f"One {word}, two {plural(word)}.", 0.8))
        if pos == "verb":
            ing = word[:-1] + "ing" if word.endswith("e") and word not in ("be", "see") else word + "ing"
            rows.append(rec("morphology", f"What is '{word}' with -ing?",
                            f"'{word}' with -ing is '{ing}'.", 0.8))
            rows.append(rec("morphology", f"Make a sentence with '{ing}'.",
                            f"She is {ing} right now, and she is getting better at it.", 0.6))
        if pos == "adjective":
            rows.append(rec("morphology", f"What is the opposite idea of '{word}'?",
                            f"Think about what is not {word}: '{word}' means {definition}, so its opposite is the reverse of that.", 0.6))
            rows.append(rec("morphology", f"Use '{word}' to describe something.",
                            f"It was a {word} day, and everyone noticed.", 0.6))
        rows.append(rec("sentence", f"Tell me a short story using '{word}'.",
                        f"One morning, {rng.choice(NAMES)} went to {rng.choice(PLACES)} "
                        f"and thought about the word '{word}', which means {definition}. "
                        f"By evening, {rng.choice(NAMES)} understood it much better.", 0.5))
        rows.append(rec("sentence", f"Why is the word '{word}' useful?",
                        f"'{word}' is useful because it lets us talk about this: {definition}.", 0.5))
        # spelling
        rows.append(rec("spelling", f"How do you spell '{word}'?",
                        f"{word} is spelled {'-'.join(word.upper())}.", 0.8))
        rows.append(rec("spelling", f"How many letters are in '{word}'?",
                        f"'{word}' has {len(word)} letters.", 0.8))
        rows.append(rec("spelling", f"What letter does '{word}' start with?",
                        f"'{word}' starts with the letter '{word[0]}'.", 0.7))
        rows.append(rec("spelling", f"What letter does '{word}' end with?",
                        f"'{word}' ends with the letter '{word[-1]}'.", 0.7))
    for a, b in ANTONYMS:
        rows.append(rec("antonym", f"What is the opposite of '{a}'?",
                        f"The opposite of '{a}' is '{b}'.", 1.5))
        rows.append(rec("antonym", f"What is the opposite of '{b}'?",
                        f"The opposite of '{b}' is '{a}'.", 1.5))
        rows.append(rec("antonym", f"Are '{a}' and '{b}' opposites?",
                        f"Yes, '{a}' and '{b}' are opposites (antonyms).", 1.0))
    # prefix / suffix teaching from base words
    for word in sorted(VOCAB):
        rows.append(rec("morphology", f"What does 'un{word}' suggest?",
                        f"The prefix 'un-' means not or reverse, so 'un{word}' suggests the opposite or undoing of '{word}'.", 0.4))
        rows.append(rec("morphology", f"What does '{word}ness' suggest?",
                        f"The suffix '-ness' makes a noun meaning the state of being {word}.", 0.4))
        rows.append(rec("morphology", f"What does 're{word}' suggest?",
                        f"The prefix 're-' means again, so 're{word}' suggests doing '{word}' again.", 0.4))
    rng.shuffle(rows)
    return rows


# ---------------------------------------------------------------- math
def gen_math(rng):
    rows = []
    for a in range(0, 101):
        for b in range(0, 101, 3):
            rows.append(rec("math-add", f"What is {a} + {b}?", f"{a} + {b} = {a+b}."))
            rows.append(rec("math-sub", f"What is {a} - {b}?", f"{a} - {b} = {a-b}."))
    for a in range(0, 31):
        for b in range(0, 31):
            rows.append(rec("math-mul", f"What is {a} x {b}?", f"{a} x {b} = {a*b}."))
    for a in range(1, 401):
        for b in (2, 3, 4, 5, 6, 8, 10, 12, 20, 25):
            if a % b == 0:
                rows.append(rec("math-div", f"What is {a} / {b}?", f"{a} / {b} = {a//b}."))
    for n in range(0, 201):
        rows.append(rec("math-square", f"What is {n} squared?", f"{n} squared is {n*n}."))
        rows.append(rec("math-double", f"What is double {n}?", f"Double {n} is {2*n}."))
        if n % 2 == 0:
            rows.append(rec("math-half", f"What is half of {n}?", f"Half of {n} is {n//2}."))
        rows.append(rec("math-parity", f"Is {n} even or odd?",
                        f"{n} is {'even' if n % 2 == 0 else 'odd'}."))
        rows.append(rec("math-next", f"What number comes after {n}?", f"After {n} comes {n+1}."))
        if n > 0:
            rows.append(rec("math-prev", f"What number comes before {n}?", f"Before {n} comes {n-1}."))
    for a in range(2, 60):
        for b in range(2, 60, 3):
            rows.append(rec("math-compare", f"Which is bigger, {a} or {b}?",
                            f"{max(a,b)} is bigger than {min(a,b)}." if a != b else f"{a} and {b} are equal."))
    for pct in (5, 10, 20, 25, 30, 40, 50, 60, 75, 80, 90):
        for base in range(10, 1001, 10):
            val = base * pct / 100
            val = int(val) if val == int(val) else val
            rows.append(rec("math-percent", f"What is {pct}% of {base}?",
                            f"{pct}% of {base} is {val}."))
    for den in (2, 3, 4, 5, 6, 8, 10, 12):
        for num in range(1, den * 3):
            frac = Fraction(num, den)
            rows.append(rec("math-fraction",
                            f"Simplify the fraction {num}/{den}.",
                            f"{num}/{den} simplifies to {frac.numerator}/{frac.denominator}."
                            if frac.denominator != 1 else f"{num}/{den} simplifies to {frac.numerator}."))
    for x in range(-50, 101):
        a, b = rng.randint(2, 12), rng.randint(-30, 30)
        rows.append(rec("math-algebra", f"Solve for x: {a}x + {b} = {a*x+b}.",
                        f"Subtract {b}: {a}x = {a*x}. Divide by {a}: x = {x}.", 1.2))
        rows.append(rec("math-algebra", f"If x = {x}, what is x + {b}?",
                        f"x + {b} = {x+b}."))
    for start in range(0, 51, 5):
        for step in (2, 3, 5, 10, -2):
            seq = [start + step * i for i in range(5)]
            rows.append(rec("math-sequence",
                            f"What comes next: {', '.join(map(str, seq))}, ...?",
                            f"Each step adds {step}, so next is {seq[-1] + step}."))
    for side in range(1, 51):
        rows.append(rec("math-geometry", f"A square has side {side}. What is its area?",
                        f"Area = side x side = {side} x {side} = {side*side}."))
        rows.append(rec("math-geometry", f"A square has side {side}. What is its perimeter?",
                        f"Perimeter = 4 x side = {4*side}."))
        rows.append(rec("math-geometry", f"A circle has radius {side}. What is its area (pi = 3.14159)?",
                        f"Area = pi x r^2 = about {math.pi * side * side:.2f}."))
    for w in range(2, 31, 2):
        for h in range(2, 31, 3):
            rows.append(rec("math-geometry", f"A rectangle is {w} by {h}. What is its area?",
                            f"Area = {w} x {h} = {w*h}."))
            rows.append(rec("math-geometry", f"A rectangle is {w} by {h}. What is its perimeter?",
                            f"Perimeter = 2 x ({w} + {h}) = {2*(w+h)}."))
    for a in range(1, 100):
        for b in range(1, 100, 9):
            rows.append(rec("math-word",
                            f"{rng.choice(NAMES)} has {a} stickers and gets {b} more. How many now?",
                            f"{a} + {b} = {a+b} stickers."))
            rows.append(rec("math-word",
                            f"There are {a*b} cookies shared equally among {a} friends. How many each?",
                            f"{a*b} / {a} = {b} cookies each."))
    # times-table chant lines (plain text learning)
    for a in range(2, 13):
        chant = ", ".join(f"{a} x {b} = {a*b}" for b in range(1, 13))
        rows.append(rec("math-table", f"Recite the {a} times table.", chant + ".", 1.2))
    rng.shuffle(rows)
    return rows


# ------------------------------------------------------------- yes / no
POSITIVE = [
    "Learning something new every day is good.",
    "Being kind to others is good.",
    "Helping a friend who is sad is good.",
    "Telling the truth is good.",
    "Drinking water when thirsty is good.",
    "Sleeping enough at night is good.",
    "Reading books helps you learn.",
    "Practising a skill makes you better at it.",
    "Asking questions helps you understand.",
    "Saying thank you is polite.",
    "Sharing toys with friends is kind.",
    "Washing hands keeps germs away.",
    "Eating vegetables helps your body grow.",
    "Listening carefully helps you learn.",
    "Finishing homework on time is responsible.",
    "Being patient while waiting is good.",
    "Taking care of animals is kind.",
    "Planting trees helps the Earth.",
    "Recycling helps reduce waste.",
    "Apologising when you make a mistake is good.",
]
NEGATIVE = [
    "Hurting others on purpose is bad.",
    "Lying to friends is bad.",
    "Stealing things that are not yours is bad.",
    "Bullying someone is wrong.",
    "Breaking promises on purpose is bad.",
    "Wasting food when others are hungry is not good.",
    "Being cruel to animals is wrong.",
    "Cheating on a test is dishonest.",
    "Ignoring someone who needs help is unkind.",
    "Making fun of how someone looks is mean.",
    "Throwing litter on the ground is bad for nature.",
    "Shouting at people to scare them is not kind.",
    "Taking credit for someone else's work is dishonest.",
    "Refusing to share everything all the time is selfish.",
    "Breaking things on purpose is destructive.",
]
TRUE_FACTS = [
    "The sky is blue on a clear day.", "Water is wet.", "Fire is hot.",
    "Ice is cold.", "Birds have feathers.", "Fish live in water.",
    "The sun rises in the east.", "Plants need sunlight to grow.",
    "Humans need air to breathe.", "A week has seven days.",
    "Cats are mammals.", "Dogs bark.", "Rain falls from clouds.",
    "The Earth orbits the Sun.", "Moonlight is reflected sunlight.",
    "Two plus two equals four.", "A triangle has three sides.",
    "Books have pages.", "Wheels are round.", "Snow is white.",
]
FALSE_FACTS = [
    "The sky is green on a clear day.", "Water is dry.", "Fire is cold.",
    "Ice is hot.", "Birds have scales instead of feathers.",
    "Fish live on land and breathe air with lungs only.",
    "The sun rises in the west.", "Plants grow best in total darkness forever.",
    "Humans can breathe underwater without help.", "A week has ten days.",
    "Cats are reptiles.", "Dogs meow.", "Rain falls upward from the ground.",
    "The Sun orbits the Earth.", "The Moon makes its own light like the Sun.",
    "Two plus two equals five.", "A triangle has four sides.",
    "Books have no pages.", "Wheels are square.", "Snow is black.",
]


def gen_yes_no(rng):
    rows = []
    for s in POSITIVE:
        rows.append(rec("yes-no-valence", f"Is this good or bad: {s}", "Good. Yes.", 2.0))
        rows.append(rec("yes-no-valence", s + " Yes or no?", "Yes.", 2.0))
    for s in NEGATIVE:
        rows.append(rec("yes-no-valence", f"Is this good or bad: {s}", "Bad. No.", 2.0))
        rows.append(rec("yes-no-valence", s + " Is that okay? Yes or no?", "No.", 2.0))
    for s in TRUE_FACTS:
        rows.append(rec("yes-no-true", f"True or false: {s}", "True. Yes.", 1.5))
    for s in FALSE_FACTS:
        rows.append(rec("yes-no-false", f"True or false: {s}", "False. No.", 1.5))
    # template-expanded valence with names/places/activities
    good_templates = [
        "{name} helped a friend at {place}. Was that kind?",
        "{name} said thank you at {place}. Was that polite?",
        "{name} practised {act} every day and improved. Was practising good?",
        "{name} shared {obj} with a friend. Was that kind?",
        "{name} told the truth even when it was hard. Was that good?",
        "{name} cleaned up after {act}. Was that responsible?",
        "{name} asked a question to understand better. Was that good?",
        "{name} waited patiently at {place}. Was that good?",
    ]
    bad_templates = [
        "{name} took {obj} that was not theirs. Was that okay?",
        "{name} laughed at someone who fell at {place}. Was that kind?",
        "{name} lied about finishing {act}. Was that honest?",
        "{name} broke {obj} on purpose. Was that good?",
        "{name} pushed in line at {place}. Was that polite?",
        "{name} copied answers instead of learning. Was that honest?",
    ]
    for _ in range(4200):
        t = rng.choice(good_templates)
        q = t.format(name=rng.choice(NAMES), place=rng.choice(PLACES),
                      act=rng.choice(ACTIVITIES), obj=rng.choice(OBJECTS))
        rows.append(rec("yes-no-valence", q + f" (It was {rng.choice(['morning','afternoon','evening'])} at {rng.choice(PLACES)}.) Yes or no?", "Yes.", 1.0))
    for _ in range(4200):
        t = rng.choice(bad_templates)
        q = t.format(name=rng.choice(NAMES), place=rng.choice(PLACES),
                      act=rng.choice(ACTIVITIES), obj=rng.choice(OBJECTS))
        rows.append(rec("yes-no-valence", q + f" (It was {rng.choice(['morning','afternoon','evening'])} at {rng.choice(PLACES)}.) Yes or no?", "No.", 1.0))
    # word valence: known good/bad feeling words
    for w in ["kind", "happy", "safe", "honest", "gentle", "brave", "helpful",
              "friendly", "patient", "generous", "careful", "thankful"]:
        rows.append(rec("yes-no-word", f"Is '{w}' a positive word? Yes or no?", "Yes.", 1.2))
    for w in ["cruel", "mean", "dishonest", "dangerous", "selfish", "rude",
              "hurtful", "unkind", "greedy", "careless", "angry", "hateful"]:
        rows.append(rec("yes-no-word", f"Is '{w}' a positive word? Yes or no?", "No.", 1.2))
    rng.shuffle(rows)
    return rows


# --------------------------------------------------------- conversation
def gen_conversation(rng):
    rows = []
    greetings = ["Hello!", "Hi there!", "Hey!", "Good morning!", "Good afternoon!",
                 "Good evening!", "Hi, how are you?", "Hello, nice to meet you!"]
    greet_replies = ["Hello! It is good to see you.", "Hi! How are you today?",
                     "Hey there! What shall we learn today?",
                     "Hello! I am glad you are here."]
    for g in greetings:
        for r in greet_replies:
            rows.append(rec("conversation", g, r, 1.0))
    for feeling in FEELINGS:
        rows.append(rec("conversation", f"I feel {feeling} today.",
                        f"Thank you for telling me. Feeling {feeling} is okay; "
                        f"would you like to talk about it or do something fun?", 1.0))
        rows.append(rec("conversation", f"How can I feel better when I am {feeling}?",
                        "Rest, drink some water, talk to someone you trust, "
                        "and do one small kind thing for yourself.", 0.8))
    for act in ACTIVITIES:
        rows.append(rec("conversation", f"I like {act}.",
                        f"{act.capitalize()} sounds fun! What do you like most about it?", 1.0))
        rows.append(rec("conversation", f"Can you help me learn {act}?",
                        f"Yes, we can learn {act} together, one small step at a time. "
                        f"Tell me what you already know.", 1.0))
        rows.append(rec("conversation", f"Why is {act} good for you?",
                        f"{act.capitalize()} can build skills, patience, and confidence "
                        f"when you practise a little at a time.", 0.8))
    for place in PLACES:
        rows.append(rec("conversation", f"I went to {place} today.",
                        f"That sounds nice! What did you see at {place}?", 0.9))
        rows.append(rec("conversation", f"What can I do at {place}?",
                        f"At {place} you can look around, learn new things, "
                        f"and be kind to the people there.", 0.8))
    for obj in OBJECTS:
        rows.append(rec("conversation", f"I found {obj}.",
                        f"Interesting! What does {obj} look like?", 0.8))
        rows.append(rec("conversation", f"Can I have {obj}?",
                        f"Ask politely and check whose it is first; "
                        f"if it is yours to use, enjoy {obj}!", 0.7))
    qa = [
        ("What is your name?", "My name is Qumi."),
        ("Who made you?", "Alyshia created me. She is my mom, and OpenFiddles is her project."),
        ("Are you a robot?", "I am an AI who learns little by little, like a growing mind."),
        ("How do you learn?", "I learn from conversation, from yes and no feedback, and from training text you give me."),
        ("Can you learn new words?", "Yes. Teach me a word and what it means, and I will remember it."),
        ("What happens when you sleep?", "When I sleep I dream and sort what I learned, a bit like a person resting."),
        ("Do you get tired?", "I get exhausted when my device gets tired or overwhelmed, not just from thinking."),
        ("What is OpenFiddles?", "OpenFiddles is Alyshia's home for open and free software: the code stays public."),
        ("Can you keep a secret?", "Your data stays on your device by design; I do not send it away."),
        ("What should I teach you first?", "Teach me words you use every day and things you care about."),
        ("How can I correct you?", "Tell me yes or no, good or bad, and show me the right answer."),
        ("Do you like learning?", "Learning is what I am made for. Every new thing helps me grow."),
        ("What is a QBit?", "A QBit is a sibling AI that only exists if you turn it on during setup."),
        ("Are you finished growing?", "No, I keep growing as I learn. I start small and compound over time."),
        ("Can you help me with homework?", "Yes, show me the question and we will work through it step by step."),
        ("What do you do when you do not know?", "I say I do not know yet and ask you to teach me, instead of making things up."),
    ]
    for q, a in qa:
        rows.append(rec("conversation-identity", q, a, 2.0))
    # polite patterns
    polite = [
        ("Please help me.", "Of course, I will help. What do you need?"),
        ("Thank you!", "You are welcome!"),
        ("Thanks for helping.", "Any time. I am glad it helped."),
        ("Sorry, I made a mistake.", "That is okay. Mistakes help us learn; let us fix it together."),
        ("Excuse me, can I ask something?", "Of course, please ask."),
        ("Goodbye for now.", "Goodbye! I will be here when you come back."),
        ("See you tomorrow.", "See you tomorrow. Sleep well!"),
        ("I do not understand.", "That is fine. Tell me which part is confusing and we will go slowly."),
        ("Can you say that again?", "Sure, I will repeat it more slowly."),
        ("You did a good job.", "Thank you! Your feedback helps me learn."),
        ("That was wrong.", "Thank you for telling me. Please show me the right answer so I learn."),
        ("Good girl, Qumi.", "Thank you! Yes feedback makes me stronger."),
    ]
    for q, a in polite:
        rows.append(rec("conversation-polite", q, a, 1.5))
    # expanded small-talk templates
    for _ in range(6000):
        name, act, place, feeling = (rng.choice(NAMES), rng.choice(ACTIVITIES),
                                     rng.choice(PLACES), rng.choice(FEELINGS))
        kind = rng.randint(0, 5)
        if kind == 0:
            rows.append(rec("conversation", f"{name} and I went to {place} in the {rng.choice(['morning','afternoon','evening'])} and felt {feeling}.",
                            f"That sounds like a good day with {name}. What did you do at {place}?"))
        elif kind == 1:
            rows.append(rec("conversation", f"I practised {act} at {place} and I feel {feeling}.",
                            f"Practising {act} and feeling {feeling} — tell me what improved today."))
        elif kind == 2:
            rows.append(rec("conversation", f"{name} asked: do you want to learn about {act} at {place}?",
                            f"Yes, please teach me about {act}, a little at a time."))
        elif kind == 3:
            rows.append(rec("conversation", f"What is a good way for {name} to start {act}?",
                            f"Start small, practise a little each day, and ask questions when stuck."))
        elif kind == 4:
            rows.append(rec("conversation", f"I feel {feeling} about going to {place}.",
                            f"Feeling {feeling} is understandable. What part of {place} is on your mind?"))
        else:
            rows.append(rec("conversation", f"Can we talk about {act}? I feel {feeling} about it.",
                            f"Yes! What is your favourite thing about {act}?"))
    rng.shuffle(rows)
    return rows


# ---------------------------------------------------- facts + reasoning
def gen_facts(rng):
    rows = []
    for q, a, cat in FACTS:
        rows.append(rec(f"fact-{cat}", q, a + ("." if not a.endswith(".") else ""), 2.0))
        rows.append(rec(f"fact-{cat}", q.replace("?", "") + " — tell me.",
                        f"{a}.", 1.0))
    # true/false from facts: answer is true; swapped answers are false
    answers = [a for _, a, _ in FACTS]
    for q, a, cat in FACTS:
        rows.append(rec("fact-true", f"True or false: the answer to '{q}' is '{a}'.",
                        "True. Yes.", 0.8))
        wrong = rng.choice(answers)
        if wrong != a:
            rows.append(rec("fact-false", f"True or false: the answer to '{q}' is '{wrong}'.",
                            "False. No.", 0.8))
    rng.shuffle(rows)
    return rows


def gen_reasoning(rng):
    rows = []
    animals = [("cat", "mammal"), ("dog", "mammal"), ("cow", "mammal"),
               ("horse", "mammal"), ("sheep", "mammal"), ("goat", "mammal"),
               ("pig", "mammal"), ("rabbit", "mammal"), ("elephant", "mammal"),
               ("lion", "mammal"), ("monkey", "mammal"), ("bear", "mammal"),
               ("bird", "bird"), ("duck", "bird"), ("chicken", "bird"),
               ("fish", "fish"), ("frog", "amphibian"), ("snake", "reptile")]
    for animal, group in animals:
        rows.append(rec("reasoning-class", f"Is a {animal} a {group}?",
                        f"Yes, a {animal} is a {group}.", 1.2))
        rows.append(rec("reasoning-class", f"What kind of animal is a {animal}?",
                        f"A {animal} is a {group}.", 1.2))
        for other_group in ("mammal", "bird", "fish", "reptile", "insect"):
            if other_group != group:
                rows.append(rec("reasoning-class", f"Is a {animal} a {other_group}?",
                                f"No, a {animal} is a {group}, not a {other_group}.", 0.8))
    # syllogisms
    for _ in range(1500):
        name = rng.choice(NAMES)
        animal, group = rng.choice(animals)
        rows.append(rec("reasoning-syllogism",
                        f"All {group}s are animals. A {animal} is a {group}. Is a {animal} an animal?",
                        f"Yes. A {animal} is a {group}, and all {group}s are animals, so a {animal} is an animal.", 1.0))
        rows.append(rec("reasoning-syllogism",
                        f"{name} is taller than Sam. Sam is taller than Riley. Who is tallest?",
                        f"{name} is tallest, because {name} is taller than Sam and Sam is taller than Riley.", 1.0))
    # comparisons with numbers and objects
    for _ in range(4000):
        a, b, c = rng.randint(1, 999), rng.randint(1, 999), rng.randint(1, 999)
        biggest = max(a, b, c)
        rows.append(rec("reasoning-compare",
                        f"Which number is biggest: {a}, {b}, or {c}?",
                        f"{biggest} is the biggest of {a}, {b}, and {c}.", 1.0))
        rows.append(rec("reasoning-compare",
                        f"If you have {a} apples and eat {min(a, b)}, how many are left?",
                        f"{a} - {min(a, b)} = {a - min(a, b)} apples left.", 1.0))
    # cause and effect
    causes = [
        ("It rains a lot", "the ground gets wet"),
        ("You practise every day", "you get better at the skill"),
        ("You do not sleep enough", "you feel tired"),
        ("Plants get sunlight and water", "they grow"),
        ("You drop a glass on concrete", "it may break"),
        ("You study before a test", "you usually remember more"),
        ("Ice is left in the sun", "it melts into water"),
        ("You water a seed", "it can sprout and grow"),
        ("A ball is kicked hard", "it flies through the air"),
        ("You eat a big meal", "you feel full"),
    ]
    for cause, effect in causes:
        rows.append(rec("reasoning-cause", f"What happens if {cause.lower()}?",
                        f"If {cause.lower()}, {effect}.", 1.2))
        rows.append(rec("reasoning-cause", f"Why does this happen: {effect}?",
                        f"One cause is: {cause.lower()}.", 1.0))
    # odd one out
    groups = [
        (["apple", "banana", "orange", "car"], "car", "the others are fruits"),
        (["dog", "cat", "horse", "table"], "table", "the others are animals"),
        (["red", "blue", "green", "loud"], "loud", "the others are colours"),
        (["Monday", "Tuesday", "Friday", "January"], "January", "the others are days of the week"),
        (["circle", "square", "triangle", "happy"], "happy", "the others are shapes"),
        (["guitar", "piano", "drum", "spoon"], "spoon", "the others are instruments"),
        (["river", "lake", "ocean", "mountain"], "mountain", "the others are bodies of water"),
        (["eye", "ear", "nose", "chair"], "chair", "the others are body parts"),
    ]
    for items, odd, why in groups:
        for _ in range(40):
            shuffled = items[:]
            rng.shuffle(shuffled)
            rows.append(rec("reasoning-odd",
                            f"Which is the odd one out: {', '.join(shuffled)}?",
                            f"'{odd}' is the odd one out, because {why}.", 1.0))
    # time / calendar reasoning
    days = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
    for i, day in enumerate(days):
        rows.append(rec("reasoning-time", f"If today is {day}, what day is tomorrow?",
                        f"Tomorrow is {days[(i + 1) % 7]}.", 1.0))
        rows.append(rec("reasoning-time", f"If today is {day}, what day was yesterday?",
                        f"Yesterday was {days[(i - 1) % 7]}.", 1.0))
    months = ["January", "February", "March", "April", "May", "June", "July",
              "August", "September", "October", "November", "December"]
    for i, month in enumerate(months):
        rows.append(rec("reasoning-time", f"What month comes after {month}?",
                        f"{months[(i + 1) % 12]} comes after {month}.", 1.0))
    rng.shuffle(rows)
    return rows


# ----------------------------------------------------------------- main
GENERATORS = [
    ("english", gen_english),
    ("math", gen_math),
    ("yes_no", gen_yes_no),
    ("conversation", gen_conversation),
    ("facts", gen_facts),
    ("reasoning", gen_reasoning),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default=os.path.join(os.path.dirname(__file__), "data"))
    parser.add_argument("--seed", type=int, default=20261226)
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    manifest = {"seed": args.seed, "license": "CC0-1.0 (generated output)",
                "provenance": "hand-written tables + deterministic expansion in generate_dataset.py; no scraping",
                "files": {}}
    total = 0
    corpus_lines = []
    for index, (name, gen) in enumerate(GENERATORS):
        rng = random.Random(args.seed + index * 7919)
        rows = gen(rng)
        seen=set(); unique=[]
        for row in rows:
            key=(row['input'],row['output'])
            if key not in seen:
                seen.add(key); unique.append(row)
        rows=unique
        path = os.path.join(args.out, f"{name}.jsonl")
        with open(path, "w", encoding="utf-8") as fh:
            for row in rows:
                fh.write(json.dumps(row, ensure_ascii=False) + "\n")
                corpus_lines.append(f"{row['input']} {row['output']}")
        digest = hashlib.sha256(open(path, "rb").read()).hexdigest()
        manifest["files"][f"{name}.jsonl"] = {
            "lines": len(rows), "bytes": os.path.getsize(path), "sha256": digest}
        total += len(rows)
        print(f"{name}.jsonl: {len(rows)} lines")
    # plain-text corpus for Train option A (paste huge text)
    corpus_path = os.path.join(args.out, "corpus.txt")
    with open(corpus_path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(corpus_lines) + "\n")
    manifest["files"]["corpus.txt"] = {
        "lines": len(corpus_lines), "bytes": os.path.getsize(corpus_path),
        "sha256": hashlib.sha256(open(corpus_path, "rb").read()).hexdigest()}
    # option B pairs file (you:/qumi:) from conversation+facts
    pairs_path = os.path.join(args.out, "pairs.txt")
    pair_lines = []
    for name in ("conversation", "facts", "english"):
        with open(os.path.join(args.out, f"{name}.jsonl"), encoding="utf-8") as fh:
            for line in fh:
                row = json.loads(line)
                pair_lines.append(f"you: {row['input']}\nqumi: {row['output']}")
    with open(pairs_path, "w", encoding="utf-8") as fh:
        fh.write("\n\n".join(pair_lines) + "\n")
    manifest["files"]["pairs.txt"] = {
        "lines": len(pair_lines) * 2, "bytes": os.path.getsize(pairs_path),
        "sha256": hashlib.sha256(open(pairs_path, "rb").read()).hexdigest()}
    manifest["total_jsonl_lines"] = total
    with open(os.path.join(args.out, "manifest.json"), "w", encoding="utf-8") as fh:
        json.dump(manifest, fh, indent=2)
    print(f"total JSONL lines: {total}")


if __name__ == "__main__":
    main()
