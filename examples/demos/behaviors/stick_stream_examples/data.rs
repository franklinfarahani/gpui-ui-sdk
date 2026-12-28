// Adapted from UI SDK's Stick to Bottom assistant, comments, and build examples (Apache-2.0).

pub(super) const THREAD: [&str; 4] = [
    "You: I'm taking two friends on their first overnight hike next month. Where do I start?",
    "Assistant: Start with the trail. Pick one that suits the least experienced person in the group: a clear path, five to eight kilometers a day, and water close to camp.",
    "You: We found a loop around a lake, about fourteen kilometers.",
    "Assistant: That's a good length for a first trip. Walk the longer stretch on day one, while everyone is fresh, and book the campsite early if it takes reservations.\n\nCheck the forecast the evening before, and tell someone at home where you'll be and when you plan to be back.",
];

pub(super) const PROMPT: &str = "What should we pack?";

pub(super) const ANSWERS: [&str; 3] = [
    "Pack light, and split the shared gear between the three of you.\n\nFor sleeping, bring a tent, plus a sleeping bag and a mat each. For clothes, a warm layer, a rain jacket, spare socks and a hat. For cooking, a small stove, one pot, a lighter, and a cup and spoon each.\n\nCarry more water than you think you need, about two liters per person for the day, and a filter if there's a stream near camp. Add a headlamp, a first aid kit, sunscreen and a paper map in case a phone runs out.\n\nWeigh each bag before you leave. A good target is under a fifth of the weight of the person carrying it.",
    "Plan simple meals that only need boiling water.\n\nDinner can be couscous or instant noodles with a pouch of beans. Breakfast is oats with dried fruit, and coffee or tea. For the trail, pack nuts, crackers, cheese and something sweet for the last hill.\n\nPortion everything at home into one bag per meal, so nobody has to dig through a backpack in the dark. Bring a little more than you would eat at home, because walking all day makes everyone hungry.\n\nWhatever you carry in, you carry out, so pack a spare bag for rubbish.",
    "Set a pace the whole group can talk at.\n\nIf someone is too out of breath to chat, slow down. Take a short break every hour, drink before you feel thirsty, and eat a snack before the big climb instead of after it.\n\nAgree on a turnaround time before you set off. If you haven't reached camp by then, you head back or stop at the nearest safe spot, no matter how close it feels.\n\nFirst trips go best when everyone finishes with energy to spare and wants to go again.",
];

const VIEWERS: [&str; 7] = ["Maya", "Jonas", "Priya", "Sam", "Lena", "Omar", "Ivy"];

const REMARKS: [&str; 15] = [
    "Hello from the night shift!",
    "What flour is that?",
    "Mine never rises like this",
    "Taking notes",
    "How long does it rest?",
    "Look at those bubbles",
    "Can I bake it without a lidded pot?",
    "First time here, loving it",
    "My starter is named Doug",
    "So that's what folding means",
    "Does it work with rye?",
    "Making this at the weekend",
    "The crust on that last loaf!",
    "Please show the scoring again",
    "Hungry now",
];

pub(super) fn remark(id: usize) -> String {
    format!(
        "{}: {}",
        VIEWERS[id % VIEWERS.len()],
        REMARKS[id % REMARKS.len()]
    )
}

const ROUTES: [&str; 10] = [
    "/",
    "/pricing",
    "/blog",
    "/blog/spring-update",
    "/docs",
    "/docs/getting-started",
    "/about",
    "/careers",
    "/contact",
    "/account",
];

pub(super) fn build_lines() -> Vec<String> {
    let mut lines = Vec::with_capacity(45);
    lines.extend(
        [
            "Cloning the main branch",
            "Restored the build cache",
            "Installing packages",
            "Installed 214 packages",
            "Checking types",
            "No type errors",
            "Running 48 tests",
        ]
        .map(str::to_owned),
    );
    lines.extend(ROUTES.map(|route| format!("Tested {route}")));
    lines.extend(["48 tests passed", "Compiling"].map(str::to_owned));
    lines.extend(ROUTES.map(|route| format!("Compiled {route}")));
    lines.extend(
        [
            "hero.png is larger than 1 MB",
            "Optimized 38 images",
            "Rendering pages",
        ]
        .map(str::to_owned),
    );
    lines.extend(ROUTES.map(|route| format!("Rendered {route}")));
    lines.extend(
        [
            "Uploading 92 files",
            "Checking the new version",
            "Ready at preview.example.com",
        ]
        .map(str::to_owned),
    );
    lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| format!("{:.1}s {line}", (index + 1) as f64 * 0.240))
        .collect()
}
