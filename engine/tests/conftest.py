"""Pytest configuration for headless Divyr engine tests (CPU/Pillow, zero OpenGL required)."""

import pytest

import divyr


@pytest.fixture(autouse=True)
def _clean_engine_state():
    divyr.reset_fpg_registry()
    divyr.reset_model_registry()
    divyr.set_active_scheduler(None)
    divyr.set_active_collision_system_3d(None)
    yield
    divyr.reset_fpg_registry()
    divyr.reset_model_registry()
    divyr.set_active_scheduler(None)
    divyr.set_active_collision_system_3d(None)
