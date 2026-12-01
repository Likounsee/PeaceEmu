//! Toutes les pages, dans les deux dispositions et les deux modes de luminosité.

use crate::backend::{Action, Backend, Page, Typing, NES_ACTIONS};
use crate::draw::{rgb, rgba, Canvas, Weight, H};
use crate::pages_extra::*;
use ghostengine::Color;
use Weight::{Bold, Medium, Regular};
