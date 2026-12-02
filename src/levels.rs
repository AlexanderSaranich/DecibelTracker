//! Reference data: the decibel grade scale and everyday sound examples.

use eframe::egui::Color32;

/// One band on the decibel grade scale.
pub struct Grade {
    /// Inclusive lower bound in dB.
    pub min_db: f32,
    pub label: &'static str,
    pub description: &'static str,
    pub color: Color32,
}

/// Bands from quietest to loudest. A level belongs to the last band whose
/// `min_db` it reaches.
pub const GRADES: &[Grade] = &[
    Grade {
        min_db: 0.0,
        label: "Faint",
        description: "Barely audible. Very quiet surroundings.",
        color: Color32::from_rgb(70, 140, 220),
    },
    Grade {
        min_db: 30.0,
        label: "Quiet",
        description: "Calm environment. Comfortable for sleep and focus.",
        color: Color32::from_rgb(60, 180, 110),
    },
    Grade {
        min_db: 60.0,
        label: "Moderate",
        description: "Everyday activity such as conversation. Safe.",
        color: Color32::from_rgb(160, 200, 60),
    },
    Grade {
        min_db: 70.0,
        label: "Loud",
        description: "Noticeably loud. Safe, but can be tiring over time.",
        color: Color32::from_rgb(235, 200, 50),
    },
    Grade {
        min_db: 85.0,
        label: "Very Loud",
        description: "Hearing damage possible after about 8 hours a day.",
        color: Color32::from_rgb(245, 140, 40),
    },
    Grade {
        min_db: 100.0,
        label: "Dangerous",
        description: "Damage possible within about 15 minutes. Use protection.",
        color: Color32::from_rgb(225, 60, 50),
    },
    Grade {
        min_db: 120.0,
        label: "Painful",
        description: "Threshold of pain. Immediate risk of hearing damage.",
        color: Color32::from_rgb(170, 50, 170),
    },
];

pub fn grade_for(db: f32) -> &'static Grade {
    GRADES
        .iter()
        .rev()
        .find(|g| db >= g.min_db)
        .unwrap_or(&GRADES[0])
}

/// An everyday sound and its typical level.
pub struct Example {
    pub db: f32,
    pub sound: &'static str,
    pub note: &'static str,
}

pub const EXAMPLES: &[Example] = &[
    Example { db: 0.0, sound: "Threshold of human hearing", note: "The quietest sound a healthy young ear can detect" },
    Example { db: 10.0, sound: "Normal breathing", note: "" },
    Example { db: 20.0, sound: "Rustling leaves, ticking watch", note: "" },
    Example { db: 30.0, sound: "Whisper, quiet library", note: "" },
    Example { db: 40.0, sound: "Quiet room, refrigerator hum", note: "" },
    Example { db: 50.0, sound: "Moderate rainfall, quiet office", note: "" },
    Example { db: 60.0, sound: "Normal conversation", note: "At about 1 metre" },
    Example { db: 70.0, sound: "Vacuum cleaner, busy street", note: "Annoying to many people" },
    Example { db: 80.0, sound: "Alarm clock, garbage disposal", note: "" },
    Example { db: 85.0, sound: "Heavy city traffic, food blender", note: "Hearing damage possible after 8 hours" },
    Example { db: 90.0, sound: "Lawn mower, motorcycle", note: "Safe limit about 2.5 hours" },
    Example { db: 100.0, sound: "Hand drill, subway train", note: "Safe limit about 15 minutes" },
    Example { db: 110.0, sound: "Rock concert, chainsaw", note: "Safe limit under 2 minutes" },
    Example { db: 120.0, sound: "Thunderclap, ambulance siren", note: "Threshold of pain" },
    Example { db: 130.0, sound: "Jackhammer, air-raid siren", note: "" },
    Example { db: 140.0, sound: "Jet engine at take-off, gunshot", note: "Immediate damage possible" },
    Example { db: 150.0, sound: "Fireworks at 1 metre", note: "Can rupture the eardrum" },
];

/// The everyday sound whose typical level is closest to `db`.
pub fn closest_example(db: f32) -> &'static Example {
    EXAMPLES
        .iter()
        .min_by(|a, b| (a.db - db).abs().total_cmp(&(b.db - db).abs()))
        .expect("EXAMPLES is not empty")
}

/// Recommended maximum daily exposure (NIOSH: 85 dBA for 8 h, 3 dB exchange
/// rate). `None` when the level is below 85 dB.
pub fn safe_exposure(db: f32) -> Option<String> {
    if db < 85.0 {
        return None;
    }
    let minutes = 480.0 / 2f32.powf((db - 85.0) / 3.0);
    Some(if minutes >= 60.0 {
        format!("{:.1} hours", minutes / 60.0)
    } else if minutes >= 1.0 {
        format!("{minutes:.0} minutes")
    } else {
        format!("{:.0} seconds", (minutes * 60.0).max(1.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades_are_sorted_and_lookup_works() {
        assert!(GRADES.windows(2).all(|w| w[0].min_db < w[1].min_db));
        assert_eq!(grade_for(-5.0).label, "Faint");
        assert_eq!(grade_for(60.0).label, "Moderate");
        assert_eq!(grade_for(99.9).label, "Very Loud");
        assert_eq!(grade_for(200.0).label, "Painful");
    }

    #[test]
    fn closest_example_and_exposure() {
        assert_eq!(closest_example(61.0).sound, "Normal conversation");
        assert!(safe_exposure(70.0).is_none());
        assert_eq!(safe_exposure(85.0).unwrap(), "8.0 hours");
        assert_eq!(safe_exposure(100.0).unwrap(), "15 minutes");
    }
}
