# Model editor

The model editor shows a model as text and as a block diagram, beside each other. A change in one appears in the other. It runs the model and draws its curves, in a browser or as a program for the desktop.

**[Open the editor in your browser](https://vanedaltro.github.io/rustscape/editor/)**. Nothing is installed, and the model is sent nowhere.

The editor is young. [What it cannot do yet](#limits) is at the end of this page.

## A first circuit

1. Choose **File**, then **New**. The model is empty. If the old one has changes that are in no file, you are asked first.
2. Find a part in the list between the text and the diagram, such as `voltage source`, and drag it into the diagram. Bring a resistor and a reference in the same way.
3. Drag from a port of one part to a port of another one. While you drag, the ports that fit are marked. Every circuit needs one reference.
4. Select the resistor, and change its value in the panel at the right. The unit has a field of its own, for example for `kOhm`.
5. Choose **Run**. Below, choose the variables whose curves you want to see.

The text has all of this too: each part has its line below `components`, and each wire its line below `connections`. You can change either side at any time.

## What it does

- **Text:** colours, mistakes at their place while you type, proposals for names, documentation for the word below the mouse, search and replace.
- **Diagram:** parts can be placed, moved, turned, copied, renamed and removed, and wires drawn. A wire between ports that do not fit is refused, with the reason.
- **Parts:** the whole library and all [packages](packages.md) of the project, found by name, field and description, with their documentation.
- **Parameters:** a field for each parameter of the selected part, with its unit and what it means.
- **Runs:** curves grouped by unit, the last value of each variable, and messages that lead to their place. The wheel zooms the curves. Tolerances, method, fixed step and recording interval have fields of their own. A long run does not stop you from editing, and can be ended.
- **Energy:** what each part stored, turned into heat and passed on.
- **Motion:** the bodies of a mechanism, to play, turn and follow, joined with the time of the curves. For bodies in water, it shows [the surface of the sea](water.md#the-sea-in-a-picture) and mooring lines; **Sea** hides the water.
- **Radio circuits:** [S-parameters](#radio-circuits) as curves and on a Smith chart, and the spectrum of a state that repeats.
- **While a run goes on:** its curves grow and its bodies move. You can [pause it, slow it down and change its inputs](#while-a-run-goes-on).
- **Parts from CAD files:** a drawing becomes a mechanism, with masses, joints and its real shapes. [Below](#parts-from-cad-files) is how.
- **Why:** choose a moment or a stretch of a curve, and ask [why the run did that](#why-a-curve-does-that).
- **Faults:** for the selected part, [how it fails](faults.md), when, and how strongly. The curve with the fault is drawn beside the healthy one. This belongs to the window and does not change the text.
- **Best design:** choose what may change, a goal and limits, and the editor [searches the best values](#the-best-design) and writes them into the text.
- **Fit to measurements:** open a table, say what its columns are and which parameters are uncertain, and the editor [finds their values](#fit-to-measurements) and says how certain they are.
- **Tests:** the editor [runs the tests](#tests) that stand beside the model, and shows the curve of one that failed.
- **Parts inside parts:** a double click opens a part that consists of others, or a mechanism. Parts of the library are only to look at; **Make my own copy** turns one into a component of yours, which the model then uses.

The text is the model. It is an ordinary [Scape](language/reference.md) file, and the command line, the libraries and [other editors](editors.md) read it. The place of a block is kept in the comment of its line, as in `% Load at(2, 1) turn(90)`; no other file belongs to it. A diagram also shows some things that can only be changed in the text, such as loops and parts under conditions. Bodies and joints of a mechanism can be moved, turned and set in the diagram, but added, removed and connected only in the text.

## While a run goes on

Curves and bodies follow the run from its start. This does not change the results, and the run does not wait for the window.

- **Pause**, beside **Stop**, lets the run wait and go on again. You can turn the bodies and choose other curves meanwhile.
- **Speed** says how fast the run goes. **As fast as possible** is usual. `1 x` is real time, and with `0.1 x` one second of the model takes ten. It can be changed during a run, and is kept with the model. If the computer is too slow for it, the line at the top says how far the run is behind.
- **Inputs:** if the model has inputs, each has a field below the buttons as long as the run goes on. Write a number in the unit beside it and press Enter. It counts from the moment that you see. The text stays as it is.

After a run with such changes, the menu **CSV** also has **Changes of inputs, to repeat the run**. That is a small table with which the command line [repeats the run](live-view.md#the-same-run-again), if it has the same end and settings. The next **Run** begins with the inputs of the text again.

## Why a curve does that

After a run, the curves answer questions about it, with the same numbers as [`rustscape why`](why.md):

1. Click a moment in the curves, or tap it. For a stretch of time, drag over it, which also makes it larger, or use the keys [below](#keys). If you choose nothing, the question is about all that you see.
2. Open **Why?** at the top right of the curves, and choose a question. There is one for each curve, and for a stretch also one about what takes the steps of the solver there.

The answer is beside the curves, or in their place in a narrow window:

- **For a moment**, the equation that gives the variable its value, and its terms, the largest first. For a state, that is the equation for how fast it changes.
- **For a stretch**, what the change comes from: states that were changing already, inputs, the time in equations, and events. The last line says how much is not explained. If that is more than a tenth of the change, the answer says so first.
- **For what takes the steps**, the events and the variables that make steps short, and the parts that they belong to.

The parts of the answer have a dashed frame in the diagram. A button such as **line 14** goes to that place in the text, and **Show upper** to the part in the diagram. **Why upper.i?** asks about a cause at the same moment or over the same stretch, and the arrow at the top leads back to the last question.

A run keeps nothing for this, so runs are as fast as before. The first question loads an engine of its own, and each question makes the run again up to the moment that you chose. That takes about as long as the run did; you see how far it is, and **Give up** ends it. What you changed [while the run went on](#while-a-run-goes-on) and faults of parts belong to the run and to its answers.

An answer belongs to one run. It goes away when the text changes and when you run the model again. If the text was changed since the run, the editor asks you to run it first. If there is no answer, the panel says why, for example if a change over a long run needs too much memory. A shorter stretch helps then. [What "why" means here](why.md#what-why-means-here) explains how to read the numbers.

## The best design

**Best design**, in the line at the top, finds the values of parameters that make something as small or as large as possible while limits hold. The [command line](command-line.md#the-best-design) does the same with the same answer, and that page explains what the measures and the parts of the answer mean.

1. Set **Stop after** to the time that each run needs, and open **Best design**. It takes the place of the diagram.
2. Below **What may change**, add a parameter or an input. Write a part of its name, and choose one from the list. It can have any value of a range, whole numbers, or a list of values that you can buy. A number without a unit has the one beside the field, which is that of the last value if you wrote one there.
3. Add one or two **goals**, such as the smallest `time to reach` of a variable, and the **limits** that must hold.
4. If the design has to work in several situations, add a **case** for each, with the values that are different there. A limit holds in all of them and a goal counts in the worst one, unless you choose one of them. A goal can also be the average.
5. Choose **Search**. A line that does not fit the model says why.

You see how many runs there were and the best design so far. **End the search** keeps it. If a single run takes long, a second click gives up without an answer. You can edit the text, run the model and close the view meanwhile; the search goes on with the text that it began with.

The answer has the values, the goals, and the limits with those that **decide**, which are the ones to loosen for a better design. **If something changes** says how much the goal reacts to each value and limit. If the limits cannot be kept together, it names those that exclude each other. It also says whether everything was computed, or searched so that a better design can exist, and which designs failed and why. If the text, the question or the settings of the run were changed since, it says that too.

With two goals, you get a curve of compromises: designs of which none is better than another in both. Click a point or a line of the table to see that design.

- **Show its curves** runs the model with the values of the design, in one of the cases if there are some. The text stays as it is.
- **Take it into the text** writes all values of the design into the model, as one step for undo. An input has its value from outside and not from the text, and a part inside another part has a text of its own; the editor says so and changes nothing.

The question belongs to the model: the browser keeps it, a link has it, and a file that you save becomes a `.zip` with it. **Save the question** gives it alone, for `rustscape optimise model.scape --problem model.json --stop "3 s"`. **File**, then **Open**, takes such a file, also without a model for the one that is open. It asks before it replaces a question that you did not save. Choices between parts with several values each are written in that file and not here, but the editor shows them and searches with them.

## Fit to measurements

**Fit**, in the line at the top, finds the values of parameters with which the model follows a measurement. It does the same as [`rustscape fit`](command-line.md#parameters-from-measurements), with the same answer and the same warnings; that page explains how tables are read and what an answer means. [A tutorial](tutorial/measurement.md) has a public measurement with which you can try it.

1. **Open a table**: a text such as CSV. You can also drop it on the page, or choose **Paste** for cells of a spreadsheet. The measurement stays on your computer and [is sent nowhere](#privacy).
2. Look at how it was understood: what separates the columns, what begins the decimals, where the names are, and for each column its lowest and highest value and its gaps. The menus change that. If something has two meanings, such as `1,234`, the editor asks and does not guess.
3. Say what each column **is**: `time`, a variable that the model shall follow, or an input that takes its values from the table. Columns that you leave empty are not used. A button such as **surface?** is a proposal from the name of the column, and one such as **degC?** is a proposal for its unit; nothing is used before you press it. A unit that does not fit is refused beside its column. After **+-** you can say how large the errors of a measurement are, which matters if there are several.
4. Below **Uncertain parameters**, add what the measurement shall tell. A range such as 1 to 100 K/W helps; without one, any value is allowed. **start at** says where the search begins, if that is not the value of the model.
5. **Compare** shows the measurement and the model as it is, and **Fit** finds the parameters.

**Spans and values** has what fewer tables need: when the run begins, spans that only check the answer or are left out, values that hold for this table alone, and texts that stand for gaps. With several tables, each one can be for the fit or **only for checking**.

You see how often all runs were computed and the values so far. **End the fit** keeps them; if a single run takes long, a second click gives up without an answer. You can edit the text meanwhile, but a change ends the fit.

The answer begins with the values and the interval of each. If the measurement does not determine a parameter, or if several hide each other, it names them. Below are the curves: points are measured values, rings are those that only check, and the two lines are the model before and after the fit. If what is left between the measurement and the model is not random, it has a picture of its own, since then the model is wrong in some way and the intervals are too narrow. The errors of the values for the fit and of those for checking are separate lines at the end.

- **Take the values into the text** writes all of them into the model, in the units that they had there, as one step for undo. The answer then goes, because it was about the earlier text. The same happens after any other change of the model, the question or a table: no answer is shown for something that it does not belong to.
- **Save the question** gives a file for `rustscape fit model.scape --problem question.json`, with the names of the tables but not their values. **Open a table** and **File**, then **Open**, take such a file too. If its tables have the same name in different folders, open a `.zip` with the question and the folders, since a browser does not say where a single file was.

The question belongs to the model, as that for the best design: the browser keeps it, and a file that you save becomes a `.zip` with it. The tables are in neither. After a reload, the editor names those that you have to open again, and a pasted table can be saved as a file. A link has neither the question nor the table.

The editor takes tables with up to 16 MB in total, shows the first 40 columns of each, and fits up to 100,000 measured values. For more, save the question and use the command, which has no such limits. The probability of the intervals is always 95 % here, and a fit uses the tolerances and the method from **Settings**. It uses no faults of parts that you have chosen.

## Tests

**Tests**, in the line at the top, shows all [tests of the model](model-tests.md) that the open project has, from files such as `motor.test.toml`, and runs them. The words, the numbers and their order are those of `rustscape test`.

A project without tests has the button **Add a first test**. It runs the model once and writes a file with limits a little above what the model reaches now. They pass, and say nothing yet about what you want: change them in the text. You can also open a file with tests, or drop it on the page. It joins the model that is open.

- **Run all** runs every test; **Run** beside a file or a test runs only that. **Run what did not pass** appears after a failure. While tests run, the same button ends them, also in the middle of a long one.
- The list says for each test whether it passed, failed, could not run, or did not run yet. Choose one to see its part of the report. A button such as **motor.test.toml line 9** goes to that line in the text: to a limit, a misspelt name or a mistake in the file.
- A test that failed shows its curve. For a limit, a line shows the limit and a point the value that broke it. For a stored curve, you see the run, the stored curve with its tolerance, and where the run left it first and was farthest away. Other curves of the test have a button too.
- A change of a model, of the tests or of a stored curve makes results old, and the list and the report say so. No curve is shown for an old result. A change while tests run ends them.

Tests are edited as text. The buttons with lines open their file, and so does the menu above the diagram that also has your own components. There are no proposals for names in it yet.

**Stored curves** change only when you ask. **Store the curves** writes those that are missing. **Replace the stored curves** first says which file changes and how far the run is away from it. Undo does not bring the old curves back, since no text changes. The button **Put the old curves back** does, until you open another model or close or reload the page.

Tests and stored curves belong to the project: the browser keeps them, and a file that you save is a `.zip` with them, in the folders that `rustscape test` expects. A link leaves them out, and the editor says so. To bring stored curves into a browser, open such a `.zip`, since a browser does not say in which folder a single file was. The program for the desktop reads the folder beside a file with tests that you open.

The first run loads the engine for tests, which is the one for [Why](#why-a-curve-does-that). Tests run one after the other. In Chromium, Firefox and WebKit, the numbers were those of the command on the same computer, to the last digit. Between kinds of computers the last digits can differ; a test whose tolerances follow [the advice](model-tests.md#stored-curves) does not notice it. Tests in the editor read only models in Scape, so they cannot use `verilog`, and `library` names only files and folders of the open project.

## Radio circuits

**Radio**, in the line at the top, takes the place of the diagram and has two pages. Their numbers are those of [`rustscape radio`](radio.md) and [`rustscape periodic`](periodic.md).

**S-parameters** need a model with [ports](radio.md#a-matching-network), such as the example of a matching network. Write the lowest and the highest frequency and how many points there are, with equal steps or in each decade, and choose **Compute** or press Enter in a field. You see:

- the sizes in decibels and the phases of the elements that you choose above the curves, up to five at once. The picture ends 120 dB below the largest value, because less is mostly rounding; the marker says the number.
- a **Smith chart** with what comes back at each port. The middle of the chart is the reference of that port, and the lines belong to resistances and reactances divided by it.
- for two ports, the stability K and mu, and the gains MAG and MSG. Values above 10 leave the picture, since they say only that the circuit is stable.
- for two ports, the noise figure and the least possible one, if you choose **Noise figure**.

The marker is the same in all pictures. Click a curve or the Smith chart to move it, or use the keys. It says the frequency, each element, and for reflections the impedance at the port and the standing wave ratio VSWR.

**Spectrum** looks for the state that repeats, as in an amplifier or a mixer. Write the frequency with which the sources of the model repeat, and a second one if there are two signals. **Harmonics** and **Order** say how many products are kept; if they are too few, a message says so. An input has a constant value unless you give it a wave with **Wave for an input**: a peak, a frequency, a phase in degrees, and a mean value, which is 0 in the unit of the input if you write none. The means of several waves for one input add up. The example of a diode as a mixer has both waves in the model, so 2.4 GHz and 2.3 GHz are enough. Then choose a variable from the list. The table has the peaks and phases of its lines, where `1,-1` is the first frequency less the second. A phase belongs to a cosine. Lines below one part in 100 million of the largest one are left out. With two tones, **Only near the tones** shows what lies beside them, such as the third order products of two signals that are close together.

If the text or the question was changed since, the view says so. What does not fit is said there and below **Messages**, with its place if it is in the text. **Give up** ends what takes too long.

The browser keeps the question with your work, and a link has it. A saved file does not, and a change of the question is no change of the model.

The command line does more: Touchstone files, other parameters than S, group delay, other temperatures, oscillators, gains, powers and waveforms over a period. Models here cannot use netlists of SPICE or Verilog-A, so the transistor and the diode of [Designing radio circuits](radio-design.md) would have to be written in Scape.

## Parts from CAD files

A [STEP file](cad.md) from a CAD program has the parts of a machine at their places. The editor makes a mechanism of them that moves:

1. Open the STEP file with **File**, or drop it on the page. Its parts appear in space beside the text, with their names, volumes and centres. The model has not changed yet.
2. Write a **density**, such as `2700 kg/m^3`. Now the list has the masses. A part of another material gets a density or a mass of its own with **Mass**.
3. Choose **Make a new model of it**, or **Add it to this model**. The text gets a body for each part, and all of them are still fixed.
4. The list has the **joints that the shapes suggest**, with the reason of each. A click on one shows its two parts and its axis. **Accept** puts it into the text, with another kind if you choose one, **Refuse** takes it from the list, and **Accept all clear ones** takes those that nothing speaks against. **Stands still** names the part from which the others are reached; the largest one is proposed.
5. Choose **Run**, and then **Motion** below.

For a joint that nothing suggests, click a face, an edge or a hole. You see the frame that it gives, with x in red, y in green and z in blue, and where it is in space. If the place can mean several things, such as a hole and the face around it, choose one. Then choose **Join it with another place**, click the other part, and choose the kind. The two places must fit where the parts are in the file; for a hinge, both axes are in one line.

Each change of the text is one step for undo. The view of the parts can be closed and opened again with **Parts** above.

**After a change of the drawing**, open the new file. If it has the name of the old one or another one, choose **Compare with** the file of the model. The list says what is different, such as parts that are new, gone or have another shape, and the model changes only when you choose **Take the new file**. Joints, names and comments that you made [stay](cad.md#when-the-file-changes). If only shapes are different, the text may stay as it was. Then undo does not bring the old file back, and the editor says so.

Files with triangles, which are STL, OBJ and glTF, become one body each. Most of them do not say their unit, so choose it. Their faces give no frames and suggest no joints.

The CAD files belong to the model. A `.zip` file has them, and the browser keeps them with your work as far as it has room; if it has none, the editor says so, and then only a saved file is safe. A link cannot carry them. A model has one file with each name: another file with the same name comes in place of the old one only after you have compared them. If a text names a file that the model does not have, open the missing file too.

## Keys

On a Mac, use Cmd where the table says Ctrl, except for proposals.

| Where | Keys | What they do |
|---|---|---|
| Everywhere | Ctrl+Enter | Run the model |
| Text | Ctrl+Space | Propose names. On a Mac also Alt+Escape |
| Text | Ctrl+K, then Ctrl+I | Show the documentation at the cursor |
| Text | Ctrl+F | Search |
| Text | Ctrl+H, on a Mac Cmd+Shift+F | Search and replace |
| Text and diagram | Ctrl+Z, Ctrl+Y, on a Mac Cmd+Z, Cmd+Shift+Z | Undo, redo. Both share one history |
| Text and diagram | Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+A | Copy, cut, paste, select all |
| Diagram | R, Shift+R | Turn the selected parts |
| Diagram | O | Open the selected part, like a double click |
| Diagram | F2 or Enter | Give the selected part a new name |
| Diagram | Arrows | Move the selected parts |
| Diagram | Delete or Backspace | Remove what is selected |
| Diagram | + and -, 0 | Larger, smaller, show everything |
| Diagram | Escape | End what the mouse does, or select nothing |
| Curves | Left, right, Page Up, Page Down | Choose a moment, by a hundredth or a tenth of what you see |
| Curves | Home, End | Choose the first or the last moment that you see |
| Curves | Shift with one of these | Choose a stretch from the moment that was chosen |
| Curves | Enter | Ask why about the first curve |
| Curves | Escape | Choose nothing, then close the answer |
| Answer beside the curves | Backspace, Escape | Go back to the last question, close the answer |
| List of tests | Up, down, Home, End | Choose a test or a file |
| List of tests | Enter | Run what is chosen, or everything |
| List of tests | Escape | Choose nothing, which shows the whole report |
| Pictures of radio circuits | Left, right | Move the marker by one frequency, and with Shift by ten |
| Pictures of radio circuits | Home, End | Move the marker to the first or the last frequency |

In the diagram, the wheel moves the view, and with Ctrl it zooms. Dragging with the right or the middle button moves the view too. Dragging from an empty place selects what is inside the frame, and Shift adds to a selection.

## Files

The menu **File** opens and saves models. A model of one component is a file that ends in `.scape`. One with components of your own, such as copies of parts, with CAD files, with [tests](#tests) or with a question for the best design or a fit is a `.zip` with all of them. You can also drop files on the page. **Examples** has models of each field, among them a [robot arm from a CAD file](cad.md#a-robot-to-begin-with). Results can be saved as comma-separated values.

A browser keeps the last work of each tab by itself, so it is there again after a reload or a crash; the menu **File** lists earlier work. This is no replacement for a file: the browser keeps at most 20 earlier works, and fewer when its storage is full. Copies of a newer work go first, then works that are in a file or were never changed, then the oldest. Deleting the data of the site deletes all of it. The program for the desktop does not keep anything by itself, but asks before it closes.

A **link** contains the whole model with its settings, so whoever has the link has the model. A model with more than 32,000 letters in its link needs a file.

## Privacy

The page and its engine run on your computer. The page asks only its own site for files, which are the program, its fonts and the packages; its rules for the browser forbid every other host. Your model is in none of these requests. A link has the model behind its `#`, a part of the address that browsers do not send. The work that the browser keeps stays in this browser. Tables with measurements are not even kept there: they are gone when you close or reload the page. There are no accounts and no statistics. As with any page, the server that hosts it sees that somebody loaded it.

The program for the desktop contains the engine and all packages, and needs no network.

## Browsers, phones and screen readers

The page needs WebGPU or WebGL 2, which current versions of Chrome, Firefox and Safari have. It loads about 5 MB for the editor and 3 MB for the engine, and only when you open it. Of the other pages of the site, only the one that runs models loads the engine too, and none loads the editor. The search for the best design and models with [bodies in water](multibody.md#bodies-in-water) need a larger engine with another 3 MB, which is loaded when you first open **Best design** or such a model. Questions about [radio circuits](#radio-circuits) have an engine of their own, also with 3 MB, which is loaded with the first **Compute** or the first wave for an input, and so do questions about [why a curve does something](#why-a-curve-does-that) and [fits to measurements](#fit-to-measurements). [Tests](#tests) use that for questions about a curve.

It is made for a computer with a mouse or a touchpad. On a phone, and in a window narrower than 700 pixels, it loads nothing large at first: it says that it needs more room, and offers the page with the text editor. You can still open it there. Of touch, only the questions about [a curve](#why-a-curve-does-that) were tried.

The editor draws everything itself, so screen readers find little in it. The page that [runs a model](https://vanedaltro.github.io/rustscape/run/) as text works with them, on phones, and without WebGL.

## On the desktop

The [release](install.md) has the program for Linux, for Windows and for Macs with Apple processors, in files that begin with `rustscape-editor-`. Unpack yours and open the program. To build it in a copy of the repository, with [Rust](https://rustup.rs), this opens the editor:

```sh
just model-editor
```

This builds it with optimisations, its icon and the licences of its parts into `target/editor-program`, and packs it into `target/release-files`:

```sh
cargo xtask editor program
```

The program is not signed. If you copy it to another Mac, macOS refuses to open it until you allow it in the settings for privacy and security, and Windows may warn you.

**macOS** needs only the command line tools of Xcode to build it. **Windows** needs the C++ build tools of Visual Studio with the Windows SDK.

**Linux** needs some libraries. To build the program on Debian or Ubuntu:

```sh
sudo apt-get install pkg-config libfontconfig-dev libfreetype-dev \
  libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

To run it, these are enough: `libfontconfig1`, `libfreetype6`, `libxcb1`, `libxkbcommon0`, `libxkbcommon-x11-0`, `libvulkan1`, and a driver for Vulkan, such as `mesa-vulkan-drivers`. It uses Wayland, with `libwayland-client0`, or X11. For an entry in your menu, copy `rustscape-editor.desktop` to `~/.local/share/applications`, `rustscape-editor.svg` to `~/.local/share/icons`, and the program to a folder in your `PATH`.

A workflow of the project builds the program for Linux, macOS and Windows, and lets each one open a model, run it and save a copy, with the same results. Nobody has used it by hand on Linux or Windows yet.

## Limits

- In a browser, a search for the best design computes one run at a time, and so does a fit. The desktop program uses all processors and gives the same answer.
- Tests run one at a time, and there are no forms and no proposals for their text.
- Faults that you have chosen are not a part of that search. A search needs a model without mistakes, also at the values that the text has now.
- Faults cannot be written into the text of the model from here.
- While a run goes on, its motion cannot be played back; the accounts of energy and the messages come at its end.
- Inputs cannot be changed during a run that is compared with one with faults.
- One CAD file may have 32 MB, and all files that you open at once 48 MB. A file can also need more memory than the engine may have; a message says so, and the model stays as it is.
- Shapes for contact cannot be chosen from parts of CAD files here, only in the text.
- In a browser, a run ends early, with its results so far, when the engine uses more than 256 MB, which is half of the memory that it can have. The program for the desktop ends a run when its results need more than 1 GiB. Recording less often needs less.
- A text with a mistake has no new diagram. The last good one stays visible, and cannot be changed until the text is right again.
- Block diagrams of other products cannot be read or written.
