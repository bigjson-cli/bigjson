# map: lamps
release bigjson=0123456789abcdef0123456789abcdef01234567

## about
lamps | The lamps, in the list at the left, --lamp

## options
--read-only | no lamp can be switched

## objects
files | a lamp lights the files

## collections
lamp=<folder of lamps>/<name>/lamp.jsonl
shelf=<data>/shelf

## statuses
off "Off" open
on "On" open
broken - closed

## kinds
given "From the command line" | --lamp named it

## terms
"lamp" | Lamp | a thing that shines

## codes
not_found | "There is no lamp {name}" | text lamps.no_such_lamp
busy | "{count:plain} lamps are on" | text lamps.lamps_on
busy | "The lamp {name} cannot be used: {reason:text}" | text lamps.cannot_be_used
busy | "its bulb is burnt" | text lamps.burnt

## transitions

### T-1 off>on "Switch on"
actor: person
api: lamp.switch
perm: not --read-only
who: any tab
screen: the `Lamps` list
fn: lamps::request; lamps::Lamps::switch_on
read: lamp.list [name, state]
look: the word behind the name
g1 * not_found | the lamp is there | LampInfo.name | text lamps.no_such_lamp | fn lamps::Lamps::find
g2 given page | the user has said yes | LampInfo.state | text lamps.sure page lamps.sure_title; lamps.word_on | fn lampspanel#ask
w: lamp.usedAt=<now>
ev: lamp.updated
fx: the files are lit (files)

### T-2 on>off "Switch off"
actor: person
api: lamp.switch
perm: any
fn: lamps::Lamps::switch_off
look: the word behind the name
g1 * busy | no export needs the light | LampInfo.state | text lamps.lamps_on | fn lamps::Lamps::switch_off

### T-3 off,on>broken
actor: system
when: the bulb burns out
fn: lamps::Lamps::burn
w: lamp.state=broken

## actions

### A-1 off,on "Rename"
actor: person
api: lamp.rename
perm: any
fn: lamps::Lamps::rename
g1 * page | the lamp is still in the list | LampInfo.name | text - | fn lampspanel#ask

### A-2 none "Name a lamp"
actor: command line
api: --lamp
fn: lamps::request
g1 * cli | a name is given | --lamp | text lamps.burnt | fn lamps::request

## rules
R-1 | a name has at most 8 characters | fn lamps::checked | at A-1
R-2 | of several lamps of one name the terminal says "{count:plain} lamps have the name {name}. The last one wins." | fn lamps::request | at T-1; T-2

## effects
E-1 | switching on | the files are counted again (files) | fn lampspanel#Panel.refresh | at T-1
E-2 | renaming | the panel dims | fn lampspanel#Panel.#dim

## fields
lamp.usedAt | number | when it was switched last
LampInfo.state | LampState | the status
LampListAnswer.lamps.name | string | the name

## events
lamp.updated | "The lamp changed" | after a switch
lamp.gone | nothing | when a lamp is taken away
