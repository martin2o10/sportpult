//! Deutsche Namen fuer Kraftuebungen. Garmin nennt rund 1800 Uebungen, meist
//! als Kombination aus Bewegung, Geraet und Ausfuehrung. Genau so wird hier
//! uebersetzt: "Bankdrücken Langhantel, schräg". Bleibt ein Teil unbekannt,
//! steht der Name der Quelle in Klammern dahinter, statt ihn zu raten.

use crate::sportart::lesbar;

/// Bewegungen: (englisch, deutsch, hauptsaechlich beanspruchte Muskeln).
/// Es gewinnt der laengste passende Eintrag.
const BEWEGUNG: &[(&str, &str, &str)] = &[
    // Brust
    ("bench press", "Bankdrücken", "Brust,Trizeps,Schultern"),
    ("chest press", "Bankdrücken", "Brust,Trizeps,Schultern"),
    ("floor press", "Bodendrücken", "Brust,Trizeps"),
    ("flye", "Fliegende", "Brust"),
    ("fly", "Fliegende", "Brust"),
    ("cable crossover", "Fliegende Kabelzug", "Brust"),
    ("push up", "Liegestütz", "Brust,Trizeps,Schultern"),
    ("push ups", "Liegestütz", "Brust,Trizeps,Schultern"),
    ("pushup", "Liegestütz", "Brust,Trizeps,Schultern"),
    ("handstand push up", "Handstand-Liegestütz", "Schultern,Trizeps"),
    ("pike push up", "Pike-Liegestütz", "Schultern,Trizeps"),
    ("push up plus", "Liegestütz mit Schulterschub", "Brust,Schultern"),
    ("dip", "Dips", "Brust,Trizeps"),
    ("dips", "Dips", "Brust,Trizeps"),
    ("ring dip", "Dips an Ringen", "Brust,Trizeps"),
    ("bench dip", "Dips an der Bank", "Trizeps"),
    ("pullover", "Überzüge", "Rücken,Brust"),
    // Ruecken
    ("row", "Rudern (Kraft)", "Rücken,Bizeps"),
    ("rows", "Rudern (Kraft)", "Rücken,Bizeps"),
    // Kurzform fuer Namen mit Geraet; kommt so in keiner Quelle vor.
    ("(rudern)", "Rudern", "Rücken,Bizeps"),
    ("t bar row", "T-Bar-Rudern", "Rücken,Bizeps"),
    ("renegade row", "Rudern im Liegestütz", "Rücken,Rumpf"),
    ("inverted row", "Rudern hängend", "Rücken,Bizeps"),
    ("upright row", "Aufrechtes Rudern", "Schultern"),
    ("face pull", "Face Pull", "Schultern,Rücken"),
    ("lat pulldown", "Latzug", "Rücken,Bizeps"),
    ("latpull", "Latzug", "Rücken,Bizeps"),
    ("pulldown", "Latzug", "Rücken,Bizeps"),
    ("lat pull down", "Latzug", "Rücken,Bizeps"),
    ("straight arm pulldown", "Latzug mit gestreckten Armen", "Rücken"),
    ("pull up", "Klimmzug", "Rücken,Bizeps"),
    ("pull ups", "Klimmzug", "Rücken,Bizeps"),
    ("chin up", "Klimmzug im Untergriff", "Rücken,Bizeps"),
    ("chin ups", "Klimmzug im Untergriff", "Rücken,Bizeps"),
    ("muscle up", "Muscle-up", "Rücken,Brust,Trizeps"),
    ("shrug", "Schulterheben", "Rücken"),
    ("scapular retraction", "Schulterblätter zusammenziehen", "Rücken"),
    ("back extension", "Rückenstrecken", "Rücken,Gesäß"),
    ("back extensions", "Rückenstrecken", "Rücken,Gesäß"),
    ("spine extension", "Rückenstrecken", "Rücken"),
    ("hyperextension", "Rückenstrecken", "Rücken,Gesäß"),
    ("superman", "Superman", "Rücken,Gesäß"),
    ("rope climb", "Seilklettern", "Rücken,Bizeps"),
    // Schultern
    ("shoulder press", "Schulterdrücken", "Schultern,Trizeps"),
    ("overhead press", "Schulterdrücken", "Schultern,Trizeps"),
    ("military press", "Schulterdrücken", "Schultern,Trizeps"),
    ("strict press", "Schulterdrücken", "Schultern,Trizeps"),
    ("arnold press", "Arnold-Drücken", "Schultern,Trizeps"),
    ("push press", "Schwungdrücken", "Schultern,Trizeps,Beine"),
    ("push jerk", "Ausstoßen", "Schultern,Beine"),
    ("split jerk", "Ausstoßen im Ausfallschritt", "Schultern,Beine"),
    ("lateral raise", "Seitheben", "Schultern"),
    ("lateral raises", "Seitheben", "Schultern"),
    ("rear lateral raise", "Seitheben vorgebeugt", "Schultern,Rücken"),
    ("front raise", "Frontheben", "Schultern"),
    ("rear delt raise", "Seitheben vorgebeugt", "Schultern,Rücken"),
    ("external rotation", "Außenrotation der Schulter", "Schultern"),
    ("internal rotation", "Innenrotation der Schulter", "Schultern"),
    ("y raise", "Y-Heben", "Schultern,Rücken"),
    ("t raise", "T-Heben", "Schultern,Rücken"),
    ("w raise", "W-Heben", "Schultern,Rücken"),
    ("i raise", "I-Heben", "Schultern,Rücken"),
    ("l raise", "L-Heben", "Schultern,Rücken"),
    ("arm circles", "Armkreisen", "Schultern"),
    // Arme
    ("curl", "Bizepscurl", "Bizeps"),
    ("curls", "Bizepscurl", "Bizeps"),
    ("biceps curl", "Bizepscurl", "Bizeps"),
    ("bicep curl", "Bizepscurl", "Bizeps"),
    ("hammer curl", "Hammercurl", "Bizeps"),
    ("preacher curl", "Bizepscurl am Pult", "Bizeps"),
    ("concentration curl", "Konzentrationscurl", "Bizeps"),
    ("wrist curl", "Handgelenkcurl", "Unterarme"),
    ("zottman curl", "Zottman-Curl", "Bizeps,Unterarme"),
    ("triceps extension", "Trizepsstrecken", "Trizeps"),
    ("tricep extension", "Trizepsstrecken", "Trizeps"),
    ("overhead triceps extension", "Trizepsstrecken über Kopf", "Trizeps"),
    ("triceps press", "Trizepsdrücken", "Trizeps"),
    ("tricep press", "Trizepsdrücken", "Trizeps"),
    ("triceps pressdown", "Trizepsdrücken", "Trizeps"),
    ("pressdown", "Trizepsdrücken", "Trizeps"),
    ("rope pressdown", "Trizepsdrücken am Seil", "Trizeps"),
    ("kickback", "Trizeps-Kickback", "Trizeps"),
    ("tricep kickback", "Trizeps-Kickback", "Trizeps"),
    ("triceps kickback", "Trizeps-Kickback", "Trizeps"),
    ("skull crusher", "Stirndrücken", "Trizeps"),
    // Beine
    ("squat", "Kniebeuge", "Beine,Gesäß"),
    ("squats", "Kniebeuge", "Beine,Gesäß"),
    ("back squat", "Kniebeuge", "Beine,Gesäß"),
    ("back squats", "Kniebeuge", "Beine,Gesäß"),
    ("front squat", "Frontkniebeuge", "Beine,Rumpf"),
    ("goblet squat", "Goblet-Kniebeuge", "Beine,Gesäß"),
    ("hack squat", "Hackenschmidt-Kniebeuge", "Beine"),
    ("overhead squat", "Überkopfkniebeuge", "Beine,Schultern"),
    ("split squat", "Geteilte Kniebeuge", "Beine,Gesäß"),
    ("bulgarian split squat", "Bulgarische Kniebeuge", "Beine,Gesäß"),
    ("pistol squat", "Pistol-Kniebeuge", "Beine,Gesäß"),
    ("jump squat", "Sprungkniebeuge", "Beine"),
    ("squat jump", "Sprungkniebeuge", "Beine"),
    ("wall squat", "Wandsitz", "Beine"),
    ("wall sit", "Wandsitz", "Beine"),
    ("zercher squat", "Zercher-Kniebeuge", "Beine,Rumpf"),
    ("sumo squat", "Sumo-Kniebeuge", "Beine,Gesäß"),
    ("leg press", "Beinpresse", "Beine,Gesäß"),
    ("leg extension", "Beinstrecken", "Beine"),
    ("leg extensions", "Beinstrecken", "Beine"),
    ("leg curl", "Beinbeugen", "Beine"),
    ("hamstring curl", "Beinbeugen", "Beine"),
    ("step up", "Aufsteigen auf die Bank", "Beine,Gesäß"),
    ("lunge", "Ausfallschritt", "Beine,Gesäß"),
    ("lunges", "Ausfallschritt", "Beine,Gesäß"),
    ("reverse lunge", "Ausfallschritt rückwärts", "Beine,Gesäß"),
    ("walking lunge", "Ausfallschritt im Gehen", "Beine,Gesäß"),
    ("side lunge", "Seitlicher Ausfallschritt", "Beine,Gesäß"),
    ("lateral lunge", "Seitlicher Ausfallschritt", "Beine,Gesäß"),
    ("curtsy lunge", "Knicks-Ausfallschritt", "Beine,Gesäß"),
    ("jump lunge", "Gesprungener Ausfallschritt", "Beine"),
    ("calf raise", "Wadenheben", "Waden"),
    ("calf raises", "Wadenheben", "Waden"),
    ("deadlift", "Kreuzheben", "Rücken,Gesäß,Beine"),
    ("romanian deadlift", "Rumänisches Kreuzheben", "Beine,Gesäß,Rücken"),
    ("straight leg deadlift", "Kreuzheben mit gestreckten Beinen", "Beine,Gesäß,Rücken"),
    ("stiff leg deadlift", "Kreuzheben mit gestreckten Beinen", "Beine,Gesäß,Rücken"),
    ("sumo deadlift", "Sumo-Kreuzheben", "Beine,Gesäß,Rücken"),
    ("trap bar deadlift", "Kreuzheben Trap-Bar", "Beine,Gesäß,Rücken"),
    ("rack pull", "Kreuzheben vom Gestell", "Rücken,Gesäß"),
    ("good morning", "Good Morning", "Beine,Rücken,Gesäß"),
    ("hip raise", "Hüftheben", "Gesäß,Beine"),
    ("hip thrust", "Hüftstoßen", "Gesäß,Beine"),
    ("glute bridge", "Hüftheben am Boden", "Gesäß,Beine"),
    ("bridge", "Hüftheben am Boden", "Gesäß,Beine"),
    ("clam bridge", "Hüftheben am Boden, Knie öffnen", "Gesäß"),
    ("hip extension", "Hüftstrecken", "Gesäß"),
    ("hip abduction", "Beinabspreizen", "Gesäß"),
    ("hip adduction", "Beinanziehen", "Beine"),
    ("adduction", "Beinanziehen", "Beine"),
    ("clams", "Muschel", "Gesäß"),
    ("fire hydrant kicks", "Bein seitlich heben im Vierfüßlerstand", "Gesäß"),
    ("hip swing", "Hüftschwung", "Gesäß,Beine"),
    ("swing", "Schwung", "Gesäß,Beine"),
    ("kettlebell swing", "Kettlebell-Schwung", "Gesäß,Beine,Rücken"),
    ("box jump", "Kastensprung", "Beine"),
    ("depth jump", "Tiefsprung", "Beine"),
    // Rumpf
    ("plank", "Unterarmstütz", "Rumpf"),
    ("planks", "Unterarmstütz", "Rumpf"),
    ("side plank", "Seitstütz", "Rumpf"),
    ("reverse plank", "Rückstütz", "Rumpf,Gesäß"),
    ("mountain climber", "Bergsteiger", "Rumpf"),
    ("mountain climbers", "Bergsteiger", "Rumpf"),
    ("crunch", "Crunch", "Rumpf"),
    ("crunches", "Crunch", "Rumpf"),
    ("bicycle crunch", "Fahrrad-Crunch", "Rumpf"),
    ("reverse crunch", "Umgekehrter Crunch", "Rumpf"),
    ("side crunch", "Seitlicher Crunch", "Rumpf"),
    ("sit up", "Sit-up", "Rumpf"),
    ("sit ups", "Sit-up", "Rumpf"),
    ("situp", "Sit-up", "Rumpf"),
    ("leg raise", "Beinheben", "Rumpf"),
    ("leg raises", "Beinheben", "Rumpf"),
    ("knee raise", "Knieheben", "Rumpf"),
    ("knee raises", "Knieheben", "Rumpf"),
    ("hanging leg raise", "Beinheben hängend", "Rumpf"),
    ("hanging knee raise", "Knieheben hängend", "Rumpf"),
    ("toes to bar", "Zehen zur Stange", "Rumpf"),
    ("russian twist", "Russian Twist", "Rumpf"),
    ("side bend", "Seitbeugen", "Rumpf"),
    ("flutter kicks", "Beinschlag im Liegen", "Rumpf"),
    ("dead bug", "Käfer", "Rumpf"),
    ("bird dog", "Vierfüßler, Arm und Bein strecken", "Rumpf"),
    ("hollow rock", "Hollow Rock", "Rumpf"),
    ("l sit", "L-Sitz", "Rumpf"),
    ("v up", "Klappmesser", "Rumpf"),
    ("jackknife", "Klappmesser", "Rumpf"),
    ("ab wheel", "Bauchroller", "Rumpf"),
    ("kneeling ab wheel", "Bauchroller kniend", "Rumpf"),
    ("rollout", "Ausrollen", "Rumpf"),
    ("chop", "Holzhacker", "Rumpf"),
    ("wood chop", "Holzhacker", "Rumpf"),
    ("woodchop", "Holzhacker", "Rumpf"),
    ("pallof press", "Pallof-Drücken", "Rumpf"),
    ("bear crawl", "Bärengang", "Rumpf,Schultern"),
    ("inchworm", "Raupengang", "Rumpf"),
    // Ganzkoerper
    ("clean", "Umsetzen", "Beine,Rücken,Schultern"),
    ("power clean", "Umsetzen in den Stand", "Beine,Rücken,Schultern"),
    ("hang clean", "Umsetzen aus dem Hang", "Beine,Rücken,Schultern"),
    ("clean and jerk", "Umsetzen und Ausstoßen", "Beine,Rücken,Schultern"),
    ("clean and press", "Umsetzen und Drücken", "Beine,Rücken,Schultern"),
    ("snatch", "Reißen", "Beine,Rücken,Schultern"),
    ("power snatch", "Reißen in den Stand", "Beine,Rücken,Schultern"),
    ("hang snatch", "Reißen aus dem Hang", "Beine,Rücken,Schultern"),
    ("high pull", "Hoher Zug", "Rücken,Schultern,Beine"),
    ("thruster", "Kniebeuge mit Überkopfdrücken", "Beine,Schultern"),
    ("thrusters", "Kniebeuge mit Überkopfdrücken", "Beine,Schultern"),
    ("squat and press", "Kniebeuge mit Überkopfdrücken", "Beine,Schultern"),
    ("wall ball", "Medizinball an die Wand werfen", "Beine,Schultern"),
    ("burpee", "Burpee", "Beine,Brust,Rumpf"),
    ("burpees", "Burpee", "Beine,Brust,Rumpf"),
    ("turkish get up", "Türkisches Aufstehen", "Schultern,Rumpf"),
    ("farmers walk", "Farmers Walk", "Unterarme,Rücken"),
    ("farmers carry", "Farmers Walk", "Unterarme,Rücken"),
    ("carry", "Lasten tragen", "Unterarme,Rumpf"),
    ("jumping jack", "Hampelmann", ""),
    ("jumping jacks", "Hampelmann", ""),
    ("jump rope", "Seilspringen", "Waden"),
    ("double under", "Seilspringen, doppelter Durchschlag", "Waden"),
    ("battle rope", "Schwungseil", "Schultern"),
    ("sled push", "Schlitten schieben", "Beine"),
    ("sled pull", "Schlitten ziehen", "Beine,Rücken"),
    ("walk", "Gehen", ""),
    ("run", "Laufen (im Krafttraining)", ""),
    ("sprint", "Sprint", "Beine"),
    ("bike", "Radfahren (im Krafttraining)", ""),
    ("elliptical", "Crosstrainer", ""),
    ("warm up", "Aufwärmen", ""),
    ("stretch", "Dehnen", ""),
    ("biceps curls", "Bizepscurl", "Bizeps"),
    ("donkey calf raise", "Wadenheben vorgebeugt", "Waden"),
    ("toe raise", "Fußheben", "Waden"),
    ("woodchopper", "Holzhacker", "Rumpf"),
    ("wood chops", "Holzhacker", "Rumpf"),
    ("squat chops", "Kniebeuge mit Holzhacker", "Beine,Rumpf"),
    ("chops", "Holzhacker", "Rumpf"),
    ("rotational chop", "Holzhacker", "Rumpf"),
    ("rotational reverse chop", "Holzhacker von unten", "Rumpf"),
    ("stability chop", "Holzhacker", "Rumpf"),
    ("stability reverse chop", "Holzhacker von unten", "Rumpf"),
    ("reverse chop", "Holzhacker von unten", "Rumpf"),
    ("pull through", "Durchziehen zwischen den Beinen", "Gesäß,Beine"),
    ("kettlebell windmill", "Kettlebell-Windmühle", "Rumpf,Schultern"),
    ("front lever", "Front Lever", "Rücken,Rumpf"),
    ("bicycle", "Fahrrad-Crunch", "Rumpf"),
    ("scissors", "Scherenschlag", "Rumpf"),
    ("roll up", "Aufrollen", "Rumpf"),
    ("cat cow", "Katze und Kuh", ""),
    ("knees to elbow", "Knie zu den Ellbogen", "Rumpf"),
    ("toes to elbows", "Zehen zu den Ellbogen", "Rumpf"),
    ("knees to elbows", "Knie zu den Ellbogen", "Rumpf"),
    ("deadbug", "Käfer", "Rumpf"),
    ("double crunch", "Doppelter Crunch", "Rumpf"),
    ("oblique crunch", "Schräger Crunch", "Rumpf"),
    ("oblique cable crunch", "Schräger Crunch Kabelzug", "Rumpf"),
    ("leg lift", "Beinheben", "Rumpf"),
    ("leg levers", "Beinheben", "Rumpf"),
    ("leg circles", "Beinkreisen", "Rumpf"),
    ("hip circles", "Hüftkreisen", ""),
    ("squat thrusts", "Hockstrecksprung", "Beine,Rumpf"),
    ("squat jacks", "Hampelmann in der Kniebeuge", "Beine"),
    ("plank jacks", "Hampelmann im Unterarmstütz", "Rumpf"),
    ("triple under", "Seilspringen, dreifacher Durchschlag", "Waden"),
    ("half turkish get up", "Halbes türkisches Aufstehen", "Schultern,Rumpf"),
    ("treadmill", "Laufband", ""),
    ("spinning", "Radfahren (im Krafttraining)", ""),
    ("arm swings", "Armschwingen", ""),
    ("leg swings", "Beinschwingen", ""),
    ("box step up", "Aufsteigen auf den Kasten", "Beine,Gesäß"),
    ("shoulder taps", "Schultertippen im Stütz", "Rumpf,Schultern"),
    ("hammer curl to press", "Hammercurl mit Schulterdrücken", "Bizeps,Schultern"),
    ("curl to press", "Bizepscurl mit Schulterdrücken", "Bizeps,Schultern"),
    ("pull apart", "Band auseinanderziehen", "Schultern,Rücken"),
    ("pull aparts", "Band auseinanderziehen", "Schultern,Rücken"),
    ("clean pull", "Zug zum Umsetzen", "Beine,Rücken"),
    ("snatch pull", "Zug zum Reißen", "Beine,Rücken"),
    // Nur als Oberbegriffe von Garmin
    ("core", "Rumpfübung", "Rumpf"),
    ("cardio", "Ausdauerübung", ""),
    ("plyo", "Sprungübung", "Beine"),
    ("hip stability", "Hüftstabilität", "Gesäß"),
    ("shoulder stability", "Schulterstabilität", "Schultern"),
    ("olympic lift", "Gewichtheben", "Beine,Rücken,Schultern"),
    ("total body", "Ganzkörperübung", ""),
];

/// Geraete, sie stehen direkt hinter der Bewegung.
const GERAET: &[(&str, &str)] = &[
    ("barbell", "Langhantel"),
    ("dumbbell", "Kurzhantel"),
    ("dumbbells", "Kurzhantel"),
    ("kettlebell", "Kettlebell"),
    ("cable", "Kabelzug"),
    ("ez bar", "SZ-Stange"),
    ("smith machine", "Multipresse"),
    ("machine", "Maschine"),
    ("trap bar", "Trap-Bar"),
    ("swiss ball", "Gymnastikball"),
    ("bosu ball", "Bosuball"),
    ("medicine ball", "Medizinball"),
    ("resistance band", "Band"),
    ("band", "Band"),
    ("banded", "Band"),
    ("trx", "Schlingentrainer"),
    ("trx suspended", "Schlingentrainer"),
    ("suspended", "Schlingentrainer"),
    ("suspension", "Schlingentrainer"),
    ("weight plate", "Hantelscheibe"),
    ("sandbag", "Sandsack"),
    ("foam roller", "Faszienrolle"),
    ("ring", "Ringe"),
    ("ab wheel", "Bauchroller"),
    ("towel", "Handtuch"),
];

/// Ausfuehrung, sie steht nach einem Komma.
const ART: &[(&str, &str)] = &[
    ("incline", "schräg"),
    ("decline", "Kopf tief"),
    ("seated", "sitzend"),
    ("standing", "stehend"),
    ("lying", "liegend"),
    ("prone", "Bauchlage"),
    ("supine", "Rückenlage"),
    ("kneeling", "kniend"),
    ("half kneeling", "halb kniend"),
    ("hanging", "hängend"),
    ("side lying", "Seitlage"),
    ("bent over", "vorgebeugt"),
    ("chest supported", "Brust aufgelegt"),
    ("single arm", "einarmig"),
    ("one arm", "einarmig"),
    ("single leg", "einbeinig"),
    ("one leg", "einbeinig"),
    ("one legged", "einbeinig"),
    ("alternating", "im Wechsel"),
    ("wide grip", "weiter Griff"),
    ("wide hands", "Hände weit"),
    ("wide stance", "breiter Stand"),
    ("narrow stance", "enger Stand"),
    ("staggered stance", "versetzter Stand"),
    ("close grip", "enger Griff"),
    ("narrow grip", "enger Griff"),
    ("close hands", "Hände eng"),
    ("diamond", "Hände eng"),
    ("reverse grip", "Untergriff"),
    ("underhand grip", "Untergriff"),
    ("underhand", "Untergriff"),
    ("overhand grip", "Obergriff"),
    ("neutral grip", "neutraler Griff"),
    ("mixed grip", "Kreuzgriff"),
    ("hammer grip", "Hammergriff"),
    ("v grip", "V-Griff"),
    ("overhead", "über Kopf"),
    ("weighted", "mit Zusatzgewicht"),
    ("body weight", "ohne Gewicht"),
    ("bodyweight", "ohne Gewicht"),
    ("walking", "im Gehen"),
    ("explosive", "explosiv"),
    ("isometric", "gehalten"),
    ("partial", "halber Weg"),
    ("assisted", "mit Hilfe"),
    ("modified", "vereinfacht"),
    ("elevated feet", "Füße erhöht"),
    ("feet elevated", "Füße erhöht"),
    ("elevated", "erhöht"),
    ("bent knee", "Knie gebeugt"),
    ("straight leg", "Beine gestreckt"),
    ("straight arm", "Arme gestreckt"),
    ("bent arm", "Arme gebeugt"),
    ("hang", "aus dem Hang"),
    ("deficit", "erhöhter Stand"),
    ("reverse", "umgekehrt"),
    ("side", "seitlich"),
    ("lateral", "seitlich"),
    ("front", "vorn"),
    ("behind the back", "hinter dem Rücken"),
    ("clapping", "mit Klatschen"),
    ("kipping", "mit Schwung"),
    ("sliding", "gleitend"),
    ("low", "tief"),
    ("high", "hoch"),
    ("three way", "drei Richtungen"),
    ("3 way", "drei Richtungen"),
    ("rotational", "mit Drehung"),
    ("with twist", "mit Drehung"),
    ("and twist", "mit Drehung"),
    ("twisting", "mit Drehung"),
    ("and rotation", "mit Drehung"),
    ("and press", "mit Drücken"),
    ("to press", "mit Drücken"),
    ("and row", "mit Rudern"),
    ("and curl", "mit Bizepscurl"),
    ("and leg curl", "mit Beinbeugen"),
    ("to biceps curl", "mit Bizepscurl"),
    ("with biceps curl", "mit Bizepscurl"),
    ("with leg extension", "mit Beinstrecken"),
    ("with knee raise", "mit Knieheben"),
    ("with knee hold", "Knie gehalten"),
    ("with knee to elbow", "Knie zum Ellbogen"),
    ("with knee tuck", "mit Knieanziehen"),
    ("knee tucks", "mit Knieanziehen"),
    ("with static hold", "mit Halten"),
    ("static", "gehalten"),
    ("static hold", "gehalten"),
    ("with shoulder touch", "mit Schultertippen"),
    ("with arm raise", "mit Armheben"),
    ("with reach under", "mit Durchgreifen"),
    ("with external rotation", "mit Außenrotation"),
    ("with calf raise", "mit Wadenheben"),
    ("with feet on swiss ball", "Füße auf dem Gymnastikball"),
    ("with feet on a swiss ball", "Füße auf dem Gymnastikball"),
    ("on swiss ball", "auf dem Gymnastikball"),
    ("on bosu ball", "auf dem Bosuball"),
    ("with foot on bench", "Fuß auf der Bank"),
    ("on sliding discs", "auf Gleitscheiben"),
    ("onto box", "auf den Kasten"),
    ("on toes", "auf den Zehenspitzen"),
    ("rear foot elevated", "hinterer Fuß erhöht"),
    ("split stance", "Schrittstellung"),
    ("staggered", "versetzt"),
    ("staggered hands", "Hände versetzt"),
    ("cross body", "über Kreuz"),
    ("crossover", "über Kreuz"),
    ("crossed arms", "Arme verschränkt"),
    ("raised legs", "Beine angehoben"),
    ("extended", "gestreckt"),
    ("quadruped", "im Vierfüßlerstand"),
    ("marching", "im Marschieren"),
    ("diagonal", "diagonal"),
    ("rear", "hinten"),
    ("jumping", "gesprungen"),
    ("wheelchair", "im Rollstuhl"),
    ("two arm", "beidarmig"),
    ("double arm", "beidarmig"),
    ("45 degree", "45 Grad"),
    ("90 degree", "90 Grad"),
    ("30 degree", "30 Grad"),
    ("triple stop", "mit drei Stopps"),
    ("hollow", "im Schiffchen"),
    ("on knees", "auf den Knien"),
    ("on bench", "auf der Bank"),
    ("on a bench", "auf der Bank"),
    ("with feet on bench", "Füße auf der Bank"),
    ("with leg lift", "mit Beinheben"),
    ("with rotation", "mit Drehung"),
    ("with leg curl", "mit Beinbeugen"),
];

/// Woerter ohne eigene Bedeutung fuer den Namen.
const FUELL: &[&str] = &["with", "on", "a", "the", "and", "to", "of", "exercise", "exercises", "arm", "from", "floor", "in", "body"];

/// Findet den laengsten Eintrag, dessen Woerter zusammenhaengend vorkommen und
/// noch frei sind. Bei gleicher Laenge gewinnt der spaeteste im Namen: im
/// Englischen steht die Bewegung hinten.
fn finde<'a, T>(worte: &[String], frei: &[bool], liste: &'a [T], text: impl Fn(&T) -> &str) -> Option<(&'a T, usize, usize)> {
    let mut best: Option<(&T, usize, usize)> = None;
    for e in liste {
        let teile: Vec<&str> = text(e).split(' ').collect();
        let n = teile.len();
        for i in 0..(worte.len() + 1).saturating_sub(n) {
            if (0..n).all(|k| frei[i + k] && worte[i + k] == teile[k]) && best.map_or(true, |b| (n, i) > (b.2, b.1)) {
                best = Some((e, i, n));
            }
        }
    }
    best
}

fn worte(roh: &str) -> Vec<String> {
    // Getrennte Schreibweisen wie "BenchPress" kommen aus FIT-Dateien.
    let mut s = String::new();
    let mut klein = false;
    for c in roh.trim().chars() {
        if c.is_uppercase() && klein {
            s.push(' ');
        }
        klein = c.is_lowercase();
        s.push(if c == '_' || c == '-' { ' ' } else { c });
    }
    s.to_lowercase().split_whitespace().map(str::to_string).collect()
}

/// Ist der Name schon einer von hier? Dann bleibt er, wie er ist.
fn schon_deutsch(name: &str) -> bool {
    let klein = name.trim().to_lowercase();
    BEWEGUNG.iter().any(|b| {
        let d = b.1.to_lowercase();
        let Some(mut rest) = klein.strip_prefix(&d) else { return false };
        while let Some(g) = GERAET.iter().find_map(|g| rest.strip_prefix(&format!(" {}", g.1.to_lowercase()))) {
            rest = g;
        }
        // "Burpee" heisst in beiden Sprachen gleich: erst ein Zusatz zeigt, dass
        // der Name von hier stammt.
        (rest.is_empty() && d != b.0) || rest.starts_with(", ") || rest.starts_with(" (")
    }) || BEWEGUNG.iter().any(|b| GERAET.iter().any(|g| klein == format!("{} {}", b.1, g.1).to_lowercase()))
}

/// Schreibt einen deutschen Namen richtig, auch wenn er kleingeschrieben ankommt.
fn schreibweise(name: &str) -> String {
    if name.chars().any(char::is_uppercase) {
        return name.to_string();
    }
    let klein = name.to_lowercase();
    // Bekannte Teile in ihrer richtigen Schreibweise, laengste zuerst
    let mut teile: Vec<&str> = BEWEGUNG.iter().map(|b| b.1).chain(GERAET.iter().map(|g| g.1)).collect();
    teile.sort_by_key(|t| std::cmp::Reverse(t.len()));
    let mut out = klein.clone();
    for t in teile {
        let k = t.to_lowercase();
        if let Some(i) = out.find(&k) {
            out.replace_range(i..i + k.len(), t);
        }
    }
    gross(&out)
}

fn gross(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn uebersetzt(roh: &str) -> Option<(String, Vec<String>, bool)> {
    let w = worte(roh);
    let mut frei = vec![true; w.len()];
    let ((_, deutsch, muskeln), i, n) = finde(&w, &frei, BEWEGUNG, |b| b.0)?;
    frei[i..i + n].fill(false);
    let mut geraet: Vec<(usize, &str)> = Vec::new();
    let mut art: Vec<(usize, &str)> = Vec::new();
    while let Some((g, i, n)) = finde(&w, &frei, GERAET, |g| g.0) {
        frei[i..i + n].fill(false);
        geraet.push((i, g.1));
    }
    while let Some((a, i, n)) = finde(&w, &frei, ART, |a| a.0) {
        frei[i..i + n].fill(false);
        art.push((i, a.1));
    }
    geraet.sort();
    art.sort();
    let mut name = deutsch.to_string();
    for (_, g) in geraet {
        if !name.contains(g) {
            name += &format!(" {g}");
        }
    }
    for (_, a) in art {
        if !name.contains(a) {
            name += &format!(", {a}");
        }
    }
    // Allein waere "Rudern" mit dem Rudergeraet zu verwechseln.
    if let Some(z) = name.strip_prefix("Rudern (Kraft) ") {
        name = format!("Rudern {z}");
    }
    let rest = w.iter().zip(&frei).any(|(w, f)| *f && !FUELL.contains(&w.as_str()));
    Some((name, liste(muskeln), rest))
}

fn liste(s: &str) -> Vec<String> {
    s.split(',').filter(|x| !x.is_empty()).map(str::to_string).collect()
}

/// Deutscher Name einer Uebung. `kategorie` ist Garmins Oberbegriff und hilft,
/// wenn der genaue Name keine bekannte Bewegung nennt.
pub fn name(roh: &str, kategorie: Option<&str>) -> String {
    let roh = roh.trim();
    if roh.is_empty() || schon_deutsch(roh) {
        return schreibweise(roh);
    }
    let original = lesbar(&worte(roh).join(" "));
    match uebersetzt(roh) {
        Some((n, _, false)) => n,
        Some((n, _, true)) => format!("{n} ({original})"),
        None => match kategorie.and_then(uebersetzt) {
            Some((n, ..)) if kategorie != Some(roh) => format!("{n} ({original})"),
            // Von Menschen vergebene Namen behalten ihre Schreibweise.
            _ if roh.chars().any(char::is_lowercase) => gross(roh),
            _ => original,
        },
    }
}

/// Hauptsaechlich beanspruchte Muskelgruppen, leer wenn unbekannt.
pub fn muskeln(name: &str) -> Vec<String> {
    let klein = name.trim().to_lowercase();
    let deutsch = BEWEGUNG
        .iter()
        .filter(|b| klein.starts_with(&b.1.to_lowercase()))
        .max_by_key(|b| b.1.len())
        .map(|b| liste(b.2));
    deutsch.or_else(|| uebersetzt(name).map(|u| u.1)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{muskeln, name};

    #[test]
    fn uebersetzt_bewegung_geraet_und_ausfuehrung() {
        for (roh, soll) in [
            ("BARBELL_BENCH_PRESS", "Bankdrücken Langhantel"),
            ("INCLINE_DUMBBELL_BENCH_PRESS", "Bankdrücken Kurzhantel, schräg"),
            ("BARBELL_BACK_SQUAT", "Kniebeuge Langhantel"),
            ("Barbell high pull", "Hoher Zug Langhantel"),
            ("Leg press", "Beinpresse"),
            ("BARBELL_DEADLIFT", "Kreuzheben Langhantel"),
            ("ROMANIAN_DEADLIFT", "Rumänisches Kreuzheben"),
            ("WIDE_GRIP_LAT_PULLDOWN", "Latzug, weiter Griff"),
            ("SINGLE_ARM_CABLE_LATERAL_RAISE", "Seitheben Kabelzug, einarmig"),
            ("WEIGHTED_PULL_UP", "Klimmzug, mit Zusatzgewicht"),
            ("SEATED_CABLE_ROW", "Rudern Kabelzug, sitzend"),
            ("ROW", "Rudern (Kraft)"),
            ("KETTLEBELL_SWING", "Kettlebell-Schwung"),
            ("EZ_BAR_PREACHER_CURL", "Bizepscurl am Pult SZ-Stange"),
            ("KNEELING_AB_WHEEL", "Bauchroller kniend"),
            ("BenchPress", "Bankdrücken"),
        ] {
            assert_eq!(name(roh, None), soll, "{roh}");
        }
    }

    #[test]
    fn unbekanntes_nennt_den_namen_der_quelle() {
        assert_eq!(name("PLANK_PIKE_JACKS", None), "Unterarmstütz (Plank Pike Jacks)");
        assert_eq!(name("ELEVATOR_ABS", Some("CORE")), "Rumpfübung (Elevator Abs)");
        assert_eq!(name("Meine Spezialübung", None), "Meine Spezialübung");
    }

    #[test]
    fn deutsche_namen_bleiben_und_werden_richtig_geschrieben() {
        assert_eq!(name("bankdrücken langhantel", None), "Bankdrücken Langhantel");
        assert_eq!(name("Rudern (Kraft)", None), "Rudern (Kraft)");
        for roh in ["BARBELL_BENCH_PRESS", "PLANK_PIKE_JACKS", "WEIGHTED_PULL_UP", "SIDE_LUNGE", "FACE_PULL", "TURKISH_GET_UP", "THRUSTERS", "HAMMER_CURL", "SIT_UP"] {
            let einmal = name(roh, None);
            assert_eq!(name(&einmal, None), einmal, "zweimal übersetzt: {roh}");
        }
    }

    #[test]
    fn muskelgruppen() {
        assert_eq!(muskeln("Bankdrücken Langhantel"), ["Brust", "Trizeps", "Schultern"]);
        assert_eq!(muskeln("BARBELL_BACK_SQUAT"), ["Beine", "Gesäß"]);
        assert!(muskeln("Meine Spezialübung").is_empty());
    }
}
